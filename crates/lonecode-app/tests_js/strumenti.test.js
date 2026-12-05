// Test delle funzioni di js_p12.js (Strumenti), eseguiti con Node.js se c'è.

const fs = require('fs'), vm = require('vm');
const src = fs.readFileSync(require("path").join(__dirname, "..", "src", "ui", "js_p12.js"), 'utf8');
const ctx = {TextEncoder, TextDecoder, btoa, atob, crypto: require('crypto').webcrypto, console}; vm.createContext(ctx); vm.runInContext(src, ctx);
const eq = (a, b, m) => { if (a !== b) { console.log('FALLITO', m, JSON.stringify(a), '!==', JSON.stringify(b)); process.exitCode = 1; } };
const c = (s) => vm.runInContext('calcEval(' + JSON.stringify(s) + ')', ctx);
eq(c('(3 + 4) * 2^3'), 56, 'prec'); eq(c('-2^2'), -4, 'neg pow'); eq(c('2^3^2'), 512, 'right assoc'); eq(c('0xFF + 0b11'), 258, 'hex'); eq(c('5!'), 120, 'fact'); eq(c('sqrt(16) + abs(-2)'), 6, 'fn'); eq(c('10 % 4'), 2, 'mod'); eq(c('1,5 * 2'), 3, 'virgola'); eq(c('2**10'), 1024, '**');
for (const bad of ['1/0', '2 +', 'foo(1)', 'alert(1)', '1)', '(1']) { try { c(bad); console.log('FALLITO non rifiuta', bad); process.exitCode = 1; } catch (e) {} }
const r = (x) => vm.runInContext(x, ctx);
eq(Math.round(r('unitConvert("Temperatura","°C","°F",100)')), 212, 'temp'); eq(r('unitConvert("Dati","MiB","KiB",1)'), 1024, 'dati'); eq(r('unitConvert("Lunghezza","km","m",2)'), 2000, 'km');
eq(r('jsonToCsv(\'[{"a":1,"b":"x,y"},{"a":2,"c":true}]\')'), 'a,b,c\n1,"x,y",\n2,,true', 'json->csv');
eq(r('csvToJson("nome;eta\\nAna;30\\n\\"Bo, Ci\\";007\\n")'), JSON.stringify([{nome: 'Ana', eta: 30}, {nome: 'Bo, Ci', eta: '007'}], null, 2), 'csv->json');
eq(r('sqlMinify("SELECT a ,\\n b FROM t -- c\\n WHERE x = 1 ;")'), 'SELECT a,b FROM t WHERE x = 1;', 'sqlmin');
eq(r('b64dec(b64enc("città ✓"))'), 'città ✓', 'b64');
eq(r('CASES["snake_case"](caseWords("getHTTPResponseCode"))'), 'get_http_response_code', 'snake');
eq(r('CASES["camelCase"](caseWords("nome utente-attivo"))'), 'nomeUtenteAttivo', 'camel');
r('hashText("SHA-256","abc")').then((h) => eq(h, 'ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad', 'sha256'));
try { r('jsonParse("{\\"a\\": 1,\\n }")'); console.log('FALLITO json'); process.exitCode = 1; } catch (e) { if (!/JSON non valido/.test(e.message)) { console.log('FALLITO msg json'); process.exitCode = 1; } }
eq(r('sqlFormat("select a from t where x = \'select from\' and y > 2")'), "SELECT a\nFROM t\nWHERE x = 'select from'\n  AND y > 2\n", 'sqlformat');
try { r('genClass("python","Persona","nome; DROP")'); console.log('FALLITO gen'); process.exitCode = 1; } catch (e) {}
eq(r('genClass("ts","P","x: intero")'), "export interface P {\n  x: number;\n}\n", 'gen ts');
