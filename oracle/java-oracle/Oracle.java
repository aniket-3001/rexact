import java.io.*;
import java.nio.charset.StandardCharsets;
import java.util.*;
import java.util.regex.*;

/**
 * Reference oracle for java.util.regex (never part of the product, RULE-18).
 * stdin, one request per line, tab separated: flags, pattern (hex code points, space separated),
 * strings (hex code points per string, strings separated by ','; the empty string is an empty field).
 * stdout, one line per request: "-" when Pattern.compile rejects it, else a string of 1/0, one per
 * input, whole-string membership (Matcher.matches()), then a tab and the seconds spent inside matches().
 * Flags: i = CASE_INSENSITIVE, m = MULTILINE, s = DOTALL, x = COMMENTS,
 * u = UNICODE_CASE | UNICODE_CHARACTER_CLASS.
 */
public class Oracle {
    static String dec(String hex) {
        StringBuilder sb = new StringBuilder();
        for (String h : hex.trim().split(" ")) {
            if (!h.isEmpty()) sb.appendCodePoint(Integer.parseInt(h, 16));
        }
        return sb.toString();
    }

    public static void main(String[] a) throws IOException {
        BufferedReader in = new BufferedReader(new InputStreamReader(System.in, StandardCharsets.UTF_8));
        PrintStream out = new PrintStream(new FileOutputStream(FileDescriptor.out), false, "UTF-8");
        String line;
        while ((line = in.readLine()) != null) {
            String[] f = line.split("\t", -1);
            int flags = 0;
            for (char c : f[0].toCharArray()) {
                switch (c) {
                    case 'i': flags |= Pattern.CASE_INSENSITIVE; break;
                    case 'm': flags |= Pattern.MULTILINE; break;
                    case 's': flags |= Pattern.DOTALL; break;
                    case 'x': flags |= Pattern.COMMENTS; break;
                    case 'u': flags |= Pattern.UNICODE_CASE | Pattern.UNICODE_CHARACTER_CLASS; break;
                    default: break;
                }
            }
            Pattern p;
            try {
                p = Pattern.compile(dec(f[1]), flags);
            } catch (Throwable e) {
                out.println("-");
                continue;
            }
            StringBuilder sb = new StringBuilder();
            long spent = 0;
            if (f.length > 2) {
                for (String s : f[2].split(",", -1)) {
                    String subject = dec(s);
                    long t0 = System.nanoTime();
                    boolean m = p.matcher(subject).matches();
                    spent += System.nanoTime() - t0;
                    sb.append(m ? '1' : '0');
                }
            }
            out.println(sb + "	" + (spent / 1e9));
        }
        out.flush();
    }
}
