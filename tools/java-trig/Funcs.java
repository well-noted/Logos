import java.io.*;
import java.util.*;

/**
 * Java 17's StrictMath tan, asin, acos and pow, as hex bits, for the engine's test
 * `strict::tests::java_math_matches_bit_for_bit` (`LOGOS_JAVA_MATH=FILE`): one line each,
 * `tan X R`, `asin X R`, `acos X R` or `pow X Y R`.
 *
 *   java tools/java-trig/Funcs.java FILE
 */
public class Funcs {
    static PrintWriter w;

    static String h(double d) {
        return Long.toHexString(Double.doubleToRawLongBits(d));
    }

    static void one(String name, double x, double r) {
        w.println(name + " " + h(x) + " " + h(r));
    }

    static void pow(double x, double y) {
        w.println("pow " + h(x) + " " + h(y) + " " + h(StrictMath.pow(x, y)));
    }

    public static void main(String[] a) throws Exception {
        w = new PrintWriter(new FileWriter(a[0]));
        Random r = new Random(7);
        double[] scales = {1, 10, 1000, 1e6, 1e8, 1e10, 1e15, 1e20, 1e100, 1e300};
        double pio2 = Math.PI / 2;
        // tan: degrees as the engine takes them, random radians, next to multiples of pi/2
        for (int d = -1080; d <= 1080; d++)
            for (double off : new double[]{0, 0.5, 0.25})
                one("tan", StrictMath.toRadians(d + off), StrictMath.tan(StrictMath.toRadians(d + off)));
        for (int i = 0; i < 120000; i++) {
            double x = (r.nextDouble() - 0.5) * 2 * scales[r.nextInt(scales.length)];
            one("tan", x, StrictMath.tan(x));
        }
        for (int i = 0; i < 40000; i++) {
            double x = (r.nextDouble() - 0.5) * 3.2;
            one("tan", x, StrictMath.tan(x));
        }
        for (double k : new double[]{1, 2, 3, 4, 5, 7, 8, 100, 1000, 523598, 523600, 1e6, 1e9, 1e12, 1e15}) {
            double x = k * pio2;
            for (int u = -4; u <= 4; u++) {
                double y = x;
                for (int j = 0; j < Math.abs(u); j++) y = u > 0 ? Math.nextUp(y) : Math.nextDown(y);
                one("tan", y, StrictMath.tan(y));
                one("tan", -y, StrictMath.tan(-y));
            }
        }
        for (double x : new double[]{0.0, -0.0, 1e-300, 5e-324, 1e-9, 1e-8, 3.7e-9, Double.MAX_VALUE,
                Double.POSITIVE_INFINITY, Double.NaN, 0.6744, 0.67434, Math.PI / 4, -Math.PI / 4})
            one("tan", x, StrictMath.tan(x));
        // asin and acos on [-1, 1] and just outside
        for (int i = 0; i < 120000; i++) {
            double x = (r.nextDouble() - 0.5) * 2;
            one("asin", x, StrictMath.asin(x));
            one("acos", x, StrictMath.acos(x));
        }
        for (int i = 0; i < 40000; i++) {
            double x = (r.nextDouble() - 0.5) * 2 * Math.pow(10, -r.nextInt(20));
            one("asin", x, StrictMath.asin(x));
            one("acos", x, StrictMath.acos(x));
        }
        for (int i = 0; i < 20000; i++) {
            double x = 1 - r.nextDouble() * Math.pow(10, -r.nextInt(17));
            for (double s : new double[]{x, -x, Math.nextUp(x), Math.nextDown(x)}) {
                one("asin", s, StrictMath.asin(s));
                one("acos", s, StrictMath.acos(s));
            }
        }
        for (double x : new double[]{0.0, -0.0, 1.0, -1.0, 0.5, -0.5, 0.975, 0.97499999, 0.9750001, 0.0000001,
                1e-9, 1e-8, 5e-324, Math.nextUp(1.0), Math.nextDown(-1.0), 2.0, Double.NaN, Double.POSITIVE_INFINITY}) {
            one("asin", x, StrictMath.asin(x));
            one("acos", x, StrictMath.acos(x));
        }
        // pow: random, integers, roots, and the special values
        for (int i = 0; i < 100000; i++) {
            double x = r.nextDouble() * Math.pow(10, r.nextInt(25) - 10);
            double y = (r.nextDouble() - 0.5) * 2 * Math.pow(10, r.nextInt(4));
            pow(x, y);
            pow(-x, Math.rint(y));
        }
        for (int i = 0; i < 30000; i++) {
            pow(r.nextInt(2000) - 1000 + r.nextDouble(), r.nextInt(40) - 20);
            pow(r.nextInt(200) + 1, r.nextDouble() * 4 - 2);
            pow(1 + (r.nextDouble() - 0.5) * 1e-6, (r.nextDouble() - 0.5) * 1e9);
            pow(2.0, r.nextInt(2200) - 1100 + r.nextDouble());
            pow(10.0, r.nextInt(700) - 350 + r.nextDouble());
        }
        double[] special = {0.0, -0.0, 1.0, -1.0, 2.0, -2.0, 0.5, -0.5, 3.0, 10.0, 1e-300, 1e300, 5e-324,
                Double.MAX_VALUE, Double.MIN_NORMAL, Double.POSITIVE_INFINITY, Double.NEGATIVE_INFINITY,
                Double.NaN, 1.5, -1.5, 0.25, 4.0, 1e10, 1e-10, 2147483648.0, 9007199254740993.0, 1e308};
        for (double x : special) for (double y : special) pow(x, y);
        w.close();
    }
}
