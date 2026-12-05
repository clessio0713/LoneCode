//! Lettura minima dei file eseguibili di Windows (formato PE) e scrittura di
//! archivi .zip senza compressione. Servono a «Crea programma» per sapere di
//! quali DLL ha bisogno un .exe e per impacchettare la cartella finale.
//! Solo libreria standard; ogni lettura controlla i limiti del file.

/// Informazioni lette da un .exe o una .dll.
#[derive(Debug, Clone, PartialEq)]
pub struct PeInfo {
    /// Processore: 0x8664 = x64, 0x14c = x86 (32 bit), 0xAA64 = ARM64.
    pub machine: u16,
    /// 2 = programma con finestre, 3 = programma da console.
    pub subsystem: u16,
    /// DLL importate (normali e «delay-load»), nell'ordine del file, senza doppioni.
    pub imports: Vec<String>,
}

fn u16_at(b: &[u8], o: usize) -> Option<u16> {
    Some(u16::from_le_bytes(b.get(o..o + 2)?.try_into().ok()?))
}

fn u32_at(b: &[u8], o: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(o..o + 4)?.try_into().ok()?))
}

fn u64_at(b: &[u8], o: usize) -> Option<u64> {
    Some(u64::from_le_bytes(b.get(o..o + 8)?.try_into().ok()?))
}

/// Nome del processore in parole.
pub fn machine_name(m: u16) -> &'static str {
    match m {
        0x8664 => "Windows a 64 bit (x64)",
        0x14c => "Windows a 32 bit (x86; parte anche su Windows a 64 bit)",
        0xAA64 => "Windows su ARM64",
        _ => "processore non riconosciuto",
    }
}

/// Legge le intestazioni PE. `None` se il file non è un eseguibile di Windows valido.
pub fn parse(b: &[u8]) -> Option<PeInfo> {
    if b.get(0..2)? != b"MZ" {
        return None;
    }
    let pe = u32_at(b, 0x3c)? as usize;
    if b.get(pe..pe + 4)? != b"PE\0\0" {
        return None;
    }
    let coff = pe + 4;
    let machine = u16_at(b, coff)?;
    let nsec = u16_at(b, coff + 2)? as usize;
    let opt_size = u16_at(b, coff + 16)? as usize;
    let opt = coff + 20;
    let magic = u16_at(b, opt)?;
    let (dirs, ndirs_at, image_base) = match magic {
        0x10b => (opt + 96, opt + 92, u32_at(b, opt + 28)? as u64),
        0x20b => (opt + 112, opt + 108, u64_at(b, opt + 24)?),
        _ => return None,
    };
    let subsystem = u16_at(b, opt + 68)?;
    let ndirs = (u32_at(b, ndirs_at)? as usize).min(16);
    let sec0 = opt + opt_size;
    if nsec > 96 {
        return None;
    }
    let mut secs = Vec::with_capacity(nsec);
    for i in 0..nsec {
        let s = sec0 + i * 40;
        let vsize = u32_at(b, s + 8)? as u64;
        let va = u32_at(b, s + 12)? as u64;
        let rsize = u32_at(b, s + 16)? as u64;
        let rptr = u32_at(b, s + 20)? as u64;
        secs.push((va, vsize.max(rsize), rptr, rsize));
    }
    let off = |rva: u64| -> Option<usize> {
        secs.iter().find_map(|&(va, size, ptr, rsize)| {
            (rva >= va && rva < va + size && rva - va < rsize).then(|| (ptr + rva - va) as usize)
        })
    };
    let cstr = |rva: u64| -> Option<String> {
        let o = off(rva)?;
        let tail = b.get(o..)?;
        let end = tail.iter().take(260).position(|&c| c == 0)?;
        let s = std::str::from_utf8(&tail[..end]).ok()?;
        (!s.is_empty() && s.bytes().all(|c| c.is_ascii_graphic() || c == b' '))
            .then(|| s.to_string())
    };
    let dir = |i: usize| -> Option<(u64, u64)> {
        if i >= ndirs {
            return None;
        }
        let rva = u32_at(b, dirs + i * 8)? as u64;
        let size = u32_at(b, dirs + i * 8 + 4)? as u64;
        (rva != 0).then_some((rva, size))
    };
    let mut imports: Vec<String> = Vec::new();
    let mut add = |n: String| {
        if !imports.iter().any(|x| x.eq_ignore_ascii_case(&n)) {
            imports.push(n);
        }
    };
    // tabella delle importazioni: descrittori da 20 byte, finisce con uno tutto a zero
    if let Some((rva, _)) = dir(1) {
        if let Some(mut o) = off(rva) {
            for _ in 0..4096 {
                let Some(d) = b.get(o..o + 20) else { break };
                if d.iter().all(|&c| c == 0) {
                    break;
                }
                let name = u32_at(b, o + 12)? as u64;
                if let Some(n) = cstr(name) {
                    add(n);
                }
                o += 20;
            }
        }
    }
    // importazioni ritardate: descrittori da 32 byte
    if let Some((rva, _)) = dir(13) {
        if let Some(mut o) = off(rva) {
            for _ in 0..4096 {
                let Some(d) = b.get(o..o + 32) else { break };
                if d.iter().all(|&c| c == 0) {
                    break;
                }
                let attrs = u32_at(b, o)?;
                let mut name = u32_at(b, o + 4)? as u64;
                if attrs & 1 == 0 {
                    // formato vecchio: indirizzo assoluto invece che relativo
                    name = name.wrapping_sub(image_base);
                }
                if let Some(n) = cstr(name) {
                    add(n);
                }
                o += 32;
            }
        }
    }
    Some(PeInfo {
        machine,
        subsystem,
        imports,
    })
}

// ------------------------------------------------------------------ zip

fn crc_table() -> [u32; 256] {
    let mut t = [0u32; 256];
    for (i, v) in t.iter_mut().enumerate() {
        let mut c = i as u32;
        for _ in 0..8 {
            c = if c & 1 != 0 {
                0xEDB8_8320 ^ (c >> 1)
            } else {
                c >> 1
            };
        }
        *v = c;
    }
    t
}

pub fn crc32(data: &[u8]) -> u32 {
    let t = crc_table();
    let mut c = 0xFFFF_FFFFu32;
    for &x in data {
        c = t[((c ^ x as u32) & 0xFF) as usize] ^ (c >> 8);
    }
    c ^ 0xFFFF_FFFF
}

/// Scrive un .zip «senza compressione» (metodo store, apribile da Esplora file e
/// da qualunque programma zip). `files`: (nome nell'archivio con «/», file sul disco).
pub fn write_zip(
    dest: &std::path::Path,
    files: &[(String, std::path::PathBuf)],
    unix_exec: Option<&dyn Fn(&str) -> bool>,
) -> Result<u64, String> {
    use std::io::Write;
    if files.len() >= 65535 {
        return Err("troppi file per un .zip semplice: distribuisci la cartella".into());
    }
    let f = std::fs::File::create(dest).map_err(|e| format!("{}: {e}", dest.display()))?;
    let mut w = std::io::BufWriter::new(f);
    let mut central: Vec<u8> = Vec::new();
    let mut pos: u64 = 0;
    let too_big = || {
        "il pacchetto supera i 4 GB: un .zip semplice non basta, distribuisci la cartella"
            .to_string()
    };
    for (name, path) in files {
        let data = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let size = u32::try_from(data.len()).map_err(|_| too_big())?;
        let off = u32::try_from(pos).map_err(|_| too_big())?;
        let crc = crc32(&data);
        let nb = name.as_bytes();
        let mut h: Vec<u8> = Vec::with_capacity(30 + nb.len());
        h.extend(0x0403_4b50u32.to_le_bytes());
        h.extend(20u16.to_le_bytes()); // versione richiesta
        h.extend(0x0800u16.to_le_bytes()); // nomi in UTF-8
        h.extend(0u16.to_le_bytes()); // nessuna compressione
        h.extend(0u16.to_le_bytes()); // ora
        h.extend(0x0021u16.to_le_bytes()); // data: 1/1/1980
        h.extend(crc.to_le_bytes());
        h.extend(size.to_le_bytes());
        h.extend(size.to_le_bytes());
        h.extend((nb.len() as u16).to_le_bytes());
        h.extend(0u16.to_le_bytes());
        h.extend(nb);
        w.write_all(&h)
            .and_then(|_| w.write_all(&data))
            .map_err(|e| e.to_string())?;
        pos += h.len() as u64 + data.len() as u64;
        central.extend(0x0201_4b50u32.to_le_bytes());
        // «creato da» Unix (3) quando servono i permessi di Linux/Mac
        central.extend(
            if unix_exec.is_some() {
                0x031Eu16
            } else {
                20u16
            }
            .to_le_bytes(),
        );
        central.extend(20u16.to_le_bytes());
        central.extend(0x0800u16.to_le_bytes());
        central.extend(0u16.to_le_bytes());
        central.extend(0u16.to_le_bytes());
        central.extend(0x0021u16.to_le_bytes());
        central.extend(crc.to_le_bytes());
        central.extend(size.to_le_bytes());
        central.extend(size.to_le_bytes());
        central.extend((nb.len() as u16).to_le_bytes());
        central.extend([0u8; 8]); // extra, commento, disco, attributi interni
        let ext: u32 = match unix_exec {
            Some(f) if f(name) => 0o100755 << 16,
            Some(_) => 0o100644 << 16,
            None => 0,
        };
        central.extend(ext.to_le_bytes());
        central.extend(off.to_le_bytes());
        central.extend(nb);
    }
    let cd_off = u32::try_from(pos).map_err(|_| too_big())?;
    let mut end: Vec<u8> = Vec::new();
    end.extend(0x0605_4b50u32.to_le_bytes());
    end.extend([0u8; 4]);
    end.extend((files.len() as u16).to_le_bytes());
    end.extend((files.len() as u16).to_le_bytes());
    end.extend((central.len() as u32).to_le_bytes());
    end.extend(cd_off.to_le_bytes());
    end.extend(0u16.to_le_bytes());
    w.write_all(&central)
        .and_then(|_| w.write_all(&end))
        .and_then(|_| w.flush())
        .map_err(|e| e.to_string())?;
    Ok(pos + central.len() as u64 + end.len() as u64)
}

#[cfg(test)]
pub mod tests {
    use super::*;

    /// Costruisce un piccolo PE32+ con una sezione che contiene la tabella delle
    /// importazioni (`dlls`) e quella delle importazioni ritardate (`delayed`).
    pub fn fake_pe(machine: u16, subsystem: u16, dlls: &[&str], delayed: &[&str]) -> Vec<u8> {
        let mut b = vec![0u8; 0x400];
        b[0..2].copy_from_slice(b"MZ");
        b[0x3c..0x40].copy_from_slice(&0x80u32.to_le_bytes());
        b[0x80..0x84].copy_from_slice(b"PE\0\0");
        let coff = 0x84;
        b[coff..coff + 2].copy_from_slice(&machine.to_le_bytes());
        b[coff + 2..coff + 4].copy_from_slice(&1u16.to_le_bytes());
        b[coff + 16..coff + 18].copy_from_slice(&240u16.to_le_bytes());
        let opt = coff + 20;
        b[opt..opt + 2].copy_from_slice(&0x20bu16.to_le_bytes());
        b[opt + 68..opt + 70].copy_from_slice(&subsystem.to_le_bytes());
        b[opt + 108..opt + 112].copy_from_slice(&16u32.to_le_bytes());
        // sezione: VA 0x1000, dati al byte 0x400
        let sec = opt + 240;
        b[sec..sec + 5].copy_from_slice(b".idat");
        let mut data: Vec<u8> = Vec::new();
        let names_at = 0x200usize;
        data.resize(names_at, 0);
        let mut name_rvas = Vec::new();
        for n in dlls.iter().chain(delayed) {
            name_rvas.push(0x1000 + data.len() as u32);
            data.extend(n.as_bytes());
            data.push(0);
        }
        // descrittori normali a 0x1000, ritardati a 0x1100
        for (i, r) in name_rvas.iter().take(dlls.len()).enumerate() {
            let o = i * 20 + 12;
            data[o..o + 4].copy_from_slice(&r.to_le_bytes());
            data[i * 20] = 1; // descrittore non vuoto
        }
        for (i, r) in name_rvas.iter().skip(dlls.len()).enumerate() {
            let o = 0x100 + i * 32;
            data[o..o + 4].copy_from_slice(&1u32.to_le_bytes());
            data[o + 4..o + 8].copy_from_slice(&r.to_le_bytes());
        }
        let size = data.len() as u32;
        b[sec + 8..sec + 12].copy_from_slice(&size.to_le_bytes());
        b[sec + 12..sec + 16].copy_from_slice(&0x1000u32.to_le_bytes());
        b[sec + 16..sec + 20].copy_from_slice(&size.to_le_bytes());
        b[sec + 20..sec + 24].copy_from_slice(&0x400u32.to_le_bytes());
        let dirs = opt + 112;
        b[dirs + 8..dirs + 12].copy_from_slice(&0x1000u32.to_le_bytes());
        b[dirs + 12..dirs + 16].copy_from_slice(&40u32.to_le_bytes());
        if !delayed.is_empty() {
            b[dirs + 13 * 8..dirs + 13 * 8 + 4].copy_from_slice(&0x1100u32.to_le_bytes());
            b[dirs + 13 * 8 + 4..dirs + 13 * 8 + 8].copy_from_slice(&64u32.to_le_bytes());
        }
        b.extend(data);
        b
    }

    #[test]
    fn reads_imports_machine_and_subsystem() {
        let b = fake_pe(
            0x8664,
            3,
            &["KERNEL32.dll", "libstdc++-6.dll", "kernel32.DLL"],
            &["libfoo.dll"],
        );
        let i = parse(&b).unwrap();
        assert_eq!(i.machine, 0x8664);
        assert_eq!(i.subsystem, 3);
        assert_eq!(
            i.imports,
            vec!["KERNEL32.dll", "libstdc++-6.dll", "libfoo.dll"]
        );
        assert!(machine_name(i.machine).contains("64 bit"));
    }

    #[test]
    fn rejects_garbage_and_truncated_files_without_panicking() {
        assert!(parse(b"").is_none());
        assert!(parse(b"MZ").is_none());
        assert!(parse(b"#!/bin/sh\necho ciao\n").is_none());
        let b = fake_pe(0x8664, 3, &["a.dll"], &[]);
        for cut in [0x40, 0x90, 0x150, 0x3ff, 0x420] {
            let _ = parse(&b[..cut]); // nessun panic, qualunque esito
        }
        let mut bad = b.clone();
        bad[0x3c..0x40].copy_from_slice(&0xFFFF_FFF0u32.to_le_bytes());
        assert!(parse(&bad).is_none());
    }

    #[test]
    fn crc32_matches_the_standard_value() {
        assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
        assert_eq!(crc32(b""), 0);
    }

    #[test]
    fn zip_has_valid_structure() {
        let d = std::env::temp_dir().join(format!("lc-zip-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("a.txt"), "ciao").unwrap();
        std::fs::write(d.join("b.bin"), [0u8, 1, 2, 255]).unwrap();
        let z = d.join("p.zip");
        let n = write_zip(
            &z,
            &[
                ("P/a.txt".into(), d.join("a.txt")),
                ("P/sotto/b.bin".into(), d.join("b.bin")),
            ],
            Some(&|n: &str| n.ends_with("b.bin")),
        )
        .unwrap();
        let b = std::fs::read(&z).unwrap();
        assert_eq!(b.len() as u64, n);
        assert_eq!(&b[0..4], &0x0403_4b50u32.to_le_bytes());
        let end = b.len() - 22;
        assert_eq!(&b[end..end + 4], &0x0605_4b50u32.to_le_bytes());
        assert_eq!(u16_at(&b, end + 10), Some(2));
        let cd = u32_at(&b, end + 16).unwrap() as usize;
        assert_eq!(&b[cd..cd + 4], &0x0201_4b50u32.to_le_bytes());
        assert!(b.windows(4).any(|w| w == b"ciao"));
        if let Some(unzip) = lonecode_run::find_working("unzip") {
            let o = std::process::Command::new(&unzip)
                .arg("-tq")
                .arg(&z)
                .output()
                .unwrap();
            assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stdout));
            // estratto su Linux/Mac, il programma resta eseguibile e il testo no
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let x = d.join("x");
                let o = std::process::Command::new(&unzip)
                    .arg("-q")
                    .arg(&z)
                    .arg("-d")
                    .arg(&x)
                    .output()
                    .unwrap();
                assert!(o.status.success());
                let mode =
                    |p: &str| std::fs::metadata(x.join(p)).unwrap().permissions().mode() & 0o777;
                assert_eq!(mode("P/sotto/b.bin"), 0o755);
                assert_eq!(mode("P/a.txt"), 0o644);
            }
        }
        let _ = std::fs::remove_dir_all(&d);
    }

    /// Un vero .exe di Windows prodotto da clang + lld-link (se installati):
    /// importazione normale da KERNEL32 e ritardata da libfoo-1.dll.
    #[test]
    fn reads_a_real_windows_exe_built_by_llvm() {
        let tools = ["clang", "lld-link", "llvm-dlltool"].map(lonecode_run::find_working);
        if tools.iter().any(Option::is_none) {
            eprintln!("LLVM assente: test saltato");
            return;
        }
        let [clang, lld, dlltool] = tools.map(Option::unwrap);
        let d = std::env::temp_dir().join(format!("lc-realpe-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("m.c"), "__declspec(dllimport) int foo(void);\n__declspec(dllimport) void ExitProcess(int);\nvoid* __delayLoadHelper2(void*a,void*b){return 0;}\nint mainCRTStartup(void){ ExitProcess(foo()); return 0; }\n").unwrap();
        std::fs::write(d.join("foo.def"), "LIBRARY libfoo-1.dll\nEXPORTS\nfoo\n").unwrap();
        std::fs::write(
            d.join("k.def"),
            "LIBRARY KERNEL32.dll\nEXPORTS\nExitProcess\n",
        )
        .unwrap();
        let ok = |c: &mut std::process::Command| {
            c.current_dir(&d)
                .status()
                .map(|s| s.success())
                .unwrap_or(false)
        };
        let built = ok(std::process::Command::new(&dlltool).args([
            "-m",
            "i386:x86-64",
            "-d",
            "foo.def",
            "-l",
            "foo.lib",
        ])) && ok(std::process::Command::new(&dlltool).args([
            "-m",
            "i386:x86-64",
            "-d",
            "k.def",
            "-l",
            "k.lib",
        ])) && ok(std::process::Command::new(&clang).args([
            "--target=x86_64-pc-windows-msvc",
            "-c",
            "m.c",
            "-o",
            "m.obj",
        ])) && ok(std::process::Command::new(&lld).args([
            "/entry:mainCRTStartup",
            "/subsystem:windows",
            "/nodefaultlib",
            "m.obj",
            "foo.lib",
            "k.lib",
            "/delayload:libfoo-1.dll",
            "/out:m.exe",
        ]));
        if !built {
            eprintln!("LLVM non riesce a creare il file di prova: test saltato");
            let _ = std::fs::remove_dir_all(&d);
            return;
        }
        let i = parse(&std::fs::read(d.join("m.exe")).unwrap()).unwrap();
        assert_eq!(i.machine, 0x8664);
        assert_eq!(i.subsystem, 2);
        assert_eq!(i.imports, vec!["KERNEL32.dll", "libfoo-1.dll"]);
        let _ = std::fs::remove_dir_all(&d);
    }
}
