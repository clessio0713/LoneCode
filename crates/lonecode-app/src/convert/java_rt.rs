//! Funzioni di supporto per il codice Java generato (classe `Py`): riproducono il
//! comportamento di Python. Ogni funzione viene aggiunta solo se il programma la usa.

pub fn deps(n: &str) -> &'static [&'static str] {
    match n {
        "str" => &["repr"],
        "repr" => &["fstr"],
        "fmt" => &["str"],
        "get" | "dpop" | "lindex" | "toInt" | "toFloat" => &["Exc", "repr"],
        "idx" | "setIdx" | "charAt" | "pop" | "remove" | "sindex" | "div" | "floorDiv"
        | "floorDivD" | "mod" | "modD" | "input" | "min" | "max" | "sqrt" | "log" | "ipow"
        | "split" => &["Exc"],
        "randint" => &["RND"],
        "choice" => &["RND", "Exc"],
        _ => &[],
    }
}

pub fn code(n: &str) -> &'static str {
    match n {
        "Exc" => r#"/** Eccezione con il nome del tipo di Python (ValueError, ZeroDivisionError…). */
static class Exc extends RuntimeException {
    final String type;
    Exc(String type, String msg) { super(msg); this.type = type; }
    static final Map<String, String> PARENT = Map.of("ZeroDivisionError", "ArithmeticError", "OverflowError", "ArithmeticError", "IndexError", "LookupError", "KeyError", "LookupError");
    boolean is(String name) {
        for (Class<?> c = getClass(); c != null && c != Exc.class; c = c.getSuperclass()) if (c.getSimpleName().equals(name)) return true;
        for (String t = type; t != null; t = PARENT.get(t)) if (t.equals(name)) return true;
        return false;
    }
    /** errori di Java → errori come quelli di Python */
    static Exc of(RuntimeException e) {
        if (e instanceof Exc) return (Exc) e;
        String m = String.valueOf(e.getMessage());
        if (e instanceof ArithmeticException) return m.contains("overflow") ? new Exc("OverflowError", "numero intero troppo grande per Java (" + m + ")") : new Exc("ZeroDivisionError", "division by zero");
        if (e instanceof IndexOutOfBoundsException) return new Exc("IndexError", "list index out of range");
        if (e instanceof NumberFormatException) return new Exc("ValueError", m);
        return new Exc("RuntimeError", m);
    }
}"#,
        "truthy" => r#"static boolean truthy(Object x) {
    if (x == null) return false;
    if (x instanceof Boolean) return (Boolean) x;
    if (x instanceof Number) return ((Number) x).doubleValue() != 0;
    if (x instanceof String) return !((String) x).isEmpty();
    if (x instanceof Collection) return !((Collection<?>) x).isEmpty();
    if (x instanceof Map) return !((Map<?, ?>) x).isEmpty();
    return true;
}"#,
        "fstr" => r#"/** numero decimale scritto come in Python (2.0, 1e+16, 1.5e-05) */
static String fstr(double d) {
    if (Double.isNaN(d)) return "nan";
    if (Double.isInfinite(d)) return d > 0 ? "inf" : "-inf";
    if (d == 0) return 1 / d < 0 ? "-0.0" : "0.0";
    double a = Math.abs(d);
    String s = Double.toString(d);
    if (a >= 1e16 || a < 1e-4) {
        int e = s.indexOf('E');
        String m = s.substring(0, e), x = s.substring(e + 1);
        if (m.endsWith(".0")) m = m.substring(0, m.length() - 2);
        int ex = Integer.parseInt(x);
        return m + "e" + (ex < 0 ? "-" : "+") + (Math.abs(ex) < 10 ? "0" : "") + Math.abs(ex);
    }
    if (s.contains("E")) s = new java.math.BigDecimal(s).toPlainString();
    if (!s.contains(".")) s = s + ".0";
    return s;
}"#,
        "repr" => r#"/** come repr() di Python */
static String repr(Object o) {
    if (o == null) return "None";
    if (o instanceof String) {
        String v = (String) o;
        String q = v.contains("'") && !v.contains("\"") ? "\"" : "'";
        String r = v.replace("\\", "\\\\").replace("\n", "\\n").replace("\t", "\\t").replace("\r", "\\r");
        if (q.equals("'")) r = r.replace("'", "\\'");
        return q + r + q;
    }
    if (o instanceof Boolean) return (Boolean) o ? "True" : "False";
    if (o instanceof Double) return fstr((Double) o);
    if (o instanceof List) {
        StringBuilder b = new StringBuilder("[");
        for (Object x : (List<?>) o) { if (b.length() > 1) b.append(", "); b.append(repr(x)); }
        return b.append("]").toString();
    }
    if (o instanceof Map) {
        StringBuilder b = new StringBuilder("{");
        for (Map.Entry<?, ?> x : ((Map<?, ?>) o).entrySet()) { if (b.length() > 1) b.append(", "); b.append(repr(x.getKey())).append(": ").append(repr(x.getValue())); }
        return b.append("}").toString();
    }
    return String.valueOf(o);
}"#,
        "str" => r#"/** come str() di Python */
static String str(Object o) {
    return o instanceof String ? (String) o : repr(o);
}"#,
        "fmt" => r#"/** formato delle f-string: [allineamento][0][larghezza][.decimali][f|d|s] */
static String fmt(Object x, String spec) {
    java.util.regex.Matcher m = java.util.regex.Pattern.compile("^([<>^])?(0)?(\\d+)?(?:\\.(\\d+))?([fds])?$").matcher(spec);
    m.matches();
    String s;
    boolean num = x instanceof Number;
    if (m.group(4) != null || "f".equals(m.group(5))) s = new java.math.BigDecimal(((Number) x).doubleValue()).setScale(m.group(4) == null ? 6 : Integer.parseInt(m.group(4)), java.math.RoundingMode.HALF_EVEN).toPlainString();
    else s = str(x);
    int w = m.group(3) == null ? 0 : Integer.parseInt(m.group(3));
    if (s.length() >= w) return s;
    if (m.group(2) != null && num && m.group(1) == null) {
        boolean neg = s.startsWith("-");
        String d = neg ? s.substring(1) : s;
        return (neg ? "-" : "") + "0".repeat(w - s.length()) + d;
    }
    String al = m.group(1) != null ? m.group(1) : (num ? ">" : "<");
    if (al.equals(">")) return " ".repeat(w - s.length()) + s;
    if (al.equals("<")) return s + " ".repeat(w - s.length());
    int l = (w - s.length()) / 2;
    return " ".repeat(l) + s + " ".repeat(w - s.length() - l);
}"#,
        "dict" => r#"@SuppressWarnings("unchecked")
static <K, V> LinkedHashMap<K, V> dict(LinkedHashMap<K, V> m, Object... kv) {
    for (int i = 0; i < kv.length; i += 2) m.put((K) kv[i], (V) kv[i + 1]);
    return m;
}"#,
        "get" => r#"/** d[k] di Python: se la chiave non c'è è un errore */
static <K, V> V get(Map<K, V> d, K k) {
    if (!d.containsKey(k)) throw new Exc("KeyError", repr(k));
    return d.get(k);
}"#,
        "dpop" => r#"static <K, V> V dpop(Map<K, V> d, K k) {
    if (!d.containsKey(k)) throw new Exc("KeyError", repr(k));
    return d.remove(k);
}"#,
        "idx" => r#"/** indice di Python: i negativi contano dalla fine, fuori dai limiti è un errore */
static <T> T idx(List<T> a, long i) {
    long j = i < 0 ? i + a.size() : i;
    if (j < 0 || j >= a.size()) throw new Exc("IndexError", "list index out of range");
    return a.get((int) j);
}"#,
        "setIdx" => r#"static <T> void setIdx(List<T> a, long i, T v) {
    long j = i < 0 ? i + a.size() : i;
    if (j < 0 || j >= a.size()) throw new Exc("IndexError", "list assignment index out of range");
    a.set((int) j, v);
}"#,
        "charAt" => r#"static String charAt(String s, long i) {
    long j = i < 0 ? i + s.length() : i;
    if (j < 0 || j >= s.length()) throw new Exc("IndexError", "string index out of range");
    return String.valueOf(s.charAt((int) j));
}"#,
        "slice" => r#"/** sezione [a:b] di Python (i limiti fuori misura vengono ridotti) */
static long[] bounds(long n, long a, long b) {
    if (a < 0) a = Math.max(0, a + n);
    if (b < 0) b = Math.max(0, b + n);
    a = Math.min(a, n); b = Math.min(b, n);
    return new long[] {a, Math.max(a, b)};
}
static String slice(String s, long a, long b) {
    long[] r = bounds(s.length(), a, b);
    return s.substring((int) r[0], (int) r[1]);
}
static <T> ArrayList<T> slice(List<T> l, long a, long b) {
    long[] r = bounds(l.size(), a, b);
    return new ArrayList<>(l.subList((int) r[0], (int) r[1]));
}"#,
        "range" => r#"/** range() di Python come lista */
static ArrayList<Long> range(long b) { return range(0, b, 1); }
static ArrayList<Long> range(long a, long b) { return range(a, b, 1); }
static ArrayList<Long> range(long a, long b, long s) {
    ArrayList<Long> r = new ArrayList<>();
    for (long i = a; s > 0 ? i < b : i > b; i += s) r.add(i);
    return r;
}"#,
        "chars" => r#"/** i caratteri di una stringa, come in un ciclo for di Python */
static ArrayList<String> chars(String s) {
    ArrayList<String> r = new ArrayList<>();
    s.codePoints().forEach(c -> r.add(new String(Character.toChars(c))));
    return r;
}"#,
        "div" => r#"static double div(double a, double b) {
    if (b == 0) throw new Exc("ZeroDivisionError", "division by zero");
    return a / b;
}"#,
        "floorDiv" => r#"/** divisione intera di Python: arrotonda verso il basso anche con i negativi */
static long floorDiv(long a, long b) {
    if (b == 0) throw new Exc("ZeroDivisionError", "integer division or modulo by zero");
    return Math.floorDiv(a, b);
}"#,
        "floorDivD" => r#"static double floorDivD(double a, double b) {
    if (b == 0) throw new Exc("ZeroDivisionError", "float floor division by zero");
    return Math.floor(a / b);
}"#,
        "mod" => r#"/** resto di Python: ha il segno del divisore */
static long mod(long a, long b) {
    if (b == 0) throw new Exc("ZeroDivisionError", "integer modulo by zero");
    return Math.floorMod(a, b);
}"#,
        "modD" => r#"static double modD(double a, double b) {
    if (b == 0) throw new Exc("ZeroDivisionError", "float modulo");
    double r = a % b;
    return r != 0 && (r < 0) != (b < 0) ? r + b : r;
}"#,
        "ipow" => r#"/** potenza tra interi: errore invece di un risultato sbagliato se supera i 64 bit */
static long ipow(long b, long e) {
    if (e < 0) throw new Exc("ValueError", "esponente negativo tra interi: usa un decimale (2.0 ** -1)");
    long r = 1;
    for (long i = 0; i < e; i++) r = Math.multiplyExact(r, b);
    return r;
}"#,
        "input" => r#"/** input() di Python: legge una riga dalla tastiera */
static final java.io.BufferedReader IN = new java.io.BufferedReader(new java.io.InputStreamReader(System.in, java.nio.charset.StandardCharsets.UTF_8));
static String input(String prompt) {
    System.out.print(prompt);
    System.out.flush();
    try {
        String l = IN.readLine();
        if (l == null) throw new Exc("EOFError", "EOF when reading a line");
        return l;
    } catch (java.io.IOException e) { throw new Exc("OSError", e.getMessage()); }
}
static String input() { return input(""); }"#,
        "toInt" => r#"/** int() di Python su una stringa */
static long toInt(String s) {
    String t = s.strip().replace("_", "");
    if (!t.matches("[+-]?\\d+")) throw new Exc("ValueError", "invalid literal for int() with base 10: " + repr(s));
    try { return Long.parseLong(t.startsWith("+") ? t.substring(1) : t); }
    catch (NumberFormatException e) { throw new Exc("OverflowError", "numero intero troppo grande per Java: " + s); }
}"#,
        "toFloat" => r#"/** float() di Python su una stringa */
static double toFloat(String s) {
    String t = s.strip().toLowerCase().replace("_", "");
    if (t.matches("[+-]?(inf|infinity)")) return t.startsWith("-") ? Double.NEGATIVE_INFINITY : Double.POSITIVE_INFINITY;
    if (t.matches("[+-]?nan")) return Double.NaN;
    if (!t.matches("[+-]?(\\d+\\.?\\d*|\\.\\d+)(e[+-]?\\d+)?")) throw new Exc("ValueError", "could not convert string to float: " + repr(s));
    return Double.parseDouble(t);
}"#,
        "round" => r#"/** round() di Python: con un pareggio esatto va al numero pari */
static long round(double x) { return (long) Math.rint(x); }
static double round(double x, long n) {
    if (Double.isNaN(x) || Double.isInfinite(x)) return x;
    return new java.math.BigDecimal(x).setScale((int) n, java.math.RoundingMode.HALF_EVEN).doubleValue();
}"#,
        "min" => r#"static <T extends Comparable<T>> T min(List<T> a) {
    if (a.isEmpty()) throw new Exc("ValueError", "min() arg is an empty sequence");
    return Collections.min(a);
}"#,
        "max" => r#"static <T extends Comparable<T>> T max(List<T> a) {
    if (a.isEmpty()) throw new Exc("ValueError", "max() arg is an empty sequence");
    return Collections.max(a);
}"#,
        "minS" => "static String minS(String a, String b) { return a.compareTo(b) <= 0 ? a : b; }",
        "maxS" => "static String maxS(String a, String b) { return a.compareTo(b) >= 0 ? a : b; }",
        "sumL" => r#"static long sumL(List<Long> a) {
    long s = 0;
    for (long x : a) s = Math.addExact(s, x);
    return s;
}"#,
        "sumD" => r#"static double sumD(List<Double> a) {
    double s = 0;
    for (double x : a) s += x;
    return s;
}"#,
        "sorted" => r#"static <T extends Comparable<T>> ArrayList<T> sorted(List<T> a, boolean reverse) {
    ArrayList<T> r = new ArrayList<>(a);
    r.sort(reverse ? Collections.reverseOrder() : null);
    return r;
}"#,
        "reversed" => r#"static <T> ArrayList<T> reversed(List<T> a) {
    ArrayList<T> r = new ArrayList<>(a);
    Collections.reverse(r);
    return r;
}"#,
        "concat" => r#"static <T> ArrayList<T> concat(List<T> a, List<T> b) {
    ArrayList<T> r = new ArrayList<>(a);
    r.addAll(b);
    return r;
}"#,
        "repeat" => r#"static <T> ArrayList<T> repeat(List<T> a, long n) {
    ArrayList<T> r = new ArrayList<>();
    for (long i = 0; i < n; i++) r.addAll(a);
    return r;
}"#,
        "insert" => r#"static <T> void insert(List<T> a, long i, T x) {
    long n = a.size(), j = i < 0 ? Math.max(0, i + n) : Math.min(i, n);
    a.add((int) j, x);
}"#,
        "pop" => r#"static <T> T pop(List<T> a, long i) {
    if (a.isEmpty()) throw new Exc("IndexError", "pop from empty list");
    long j = i < 0 ? i + a.size() : i;
    if (j < 0 || j >= a.size()) throw new Exc("IndexError", "pop index out of range");
    return a.remove((int) j);
}"#,
        "remove" => r#"static <T> void remove(List<T> a, T x) {
    if (!a.remove(x)) throw new Exc("ValueError", "list.remove(x): x not in list");
}"#,
        "lindex" => r#"static <T> long lindex(List<T> a, T x) {
    int i = a.indexOf(x);
    if (i < 0) throw new Exc("ValueError", repr(x) + " is not in list");
    return i;
}"#,
        "sindex" => r#"static long sindex(String s, String x) {
    int i = s.indexOf(x);
    if (i < 0) throw new Exc("ValueError", "substring not found");
    return i;
}"#,
        "scount" => r#"static long scount(String s, String x) {
    if (x.isEmpty()) return s.length() + 1;
    long n = 0;
    for (int i = s.indexOf(x); i >= 0; i = s.indexOf(x, i + x.length())) n++;
    return n;
}"#,
        "split" => r#"/** split() di Python: senza argomenti divide sugli spazi e non lascia parti vuote */
static ArrayList<String> split(String s) {
    String t = s.strip();
    return t.isEmpty() ? new ArrayList<>() : new ArrayList<>(Arrays.asList(t.split("\\s+")));
}
static ArrayList<String> split(String s, String sep) {
    if (sep.isEmpty()) throw new Exc("ValueError", "empty separator");
    return new ArrayList<>(Arrays.asList(s.split(java.util.regex.Pattern.quote(sep), -1)));
}"#,
        "stripChars" => r#"static String stripChars(String s, String c, String how) {
    int a = 0, b = s.length();
    if (!how.equals("rstrip")) while (a < b && c.indexOf(s.charAt(a)) >= 0) a++;
    if (!how.equals("lstrip")) while (b > a && c.indexOf(s.charAt(b - 1)) >= 0) b--;
    return s.substring(a, b);
}"#,
        "title" => r#"static String title(String s) {
    StringBuilder b = new StringBuilder();
    boolean prev = false;
    for (char c : s.toCharArray()) { b.append(prev ? Character.toLowerCase(c) : Character.toUpperCase(c)); prev = Character.isLetter(c); }
    return b.toString();
}"#,
        "capitalize" => r#"static String capitalize(String s) {
    return s.isEmpty() ? s : s.substring(0, 1).toUpperCase() + s.substring(1).toLowerCase();
}"#,
        "zfill" => r#"static String zfill(String s, long w) {
    boolean sign = s.startsWith("-") || s.startsWith("+");
    String d = sign ? s.substring(1) : s;
    int n = (int) Math.max(0, w - s.length());
    return (sign ? s.substring(0, 1) : "") + "0".repeat(n) + d;
}"#,
        "center" => r#"static String center(String s, long w) {
    if (s.length() >= w) return s;
    int t = (int) w - s.length(), l = t / 2 + ((t % 2 == 1 && w % 2 == 1) ? 1 : 0);
    return " ".repeat(l) + s + " ".repeat(t - l);
}"#,
        "sqrt" => r#"static double sqrt(double x) {
    if (x < 0) throw new Exc("ValueError", "math domain error");
    return Math.sqrt(x);
}"#,
        "log" => r#"static double log(double x) {
    if (x <= 0) throw new Exc("ValueError", "math domain error");
    return Math.log(x);
}"#,
        "gcd" => r#"static long gcd(long a, long b) {
    a = Math.abs(a); b = Math.abs(b);
    while (b != 0) { long t = a % b; a = b; b = t; }
    return a;
}"#,
        "RND" => "static final Random RND = new Random();",
        "randint" => "static long randint(long a, long b) { return a + (long) (RND.nextDouble() * (b - a + 1)); }",
        "choice" => r#"static <T> T choice(List<T> a) {
    if (a.isEmpty()) throw new Exc("IndexError", "Cannot choose from an empty sequence");
    return a.get(RND.nextInt(a.size()));
}"#,
        _ => "",
    }
}
