import java.io.*;
import java.util.*;
/**
 * Java 17's StrictMath sin and cos, as hex bits, for the engine's trigonometry test
 * (`LOGOS_JAVA_TRIG=FILE`): one line each, `x sin(x) cos(x)`.
 *
 *   java tools/java-trig/Trig.java FILE
 */
public class Trig {
    public static void main(String[] a) throws Exception {
        PrintWriter w = new PrintWriter(new FileWriter(a[0]));
        Random r = new Random(42);
        double[] scales = {1, 10, 1000, 1e6, 1e8, 1e10, 1e15, 1e20, 1e50, 1e100, 1e200, 1e300};
        for (int d = -1080; d <= 1080; d++) {
            for (double off : new double[]{0, 0.5, 0.25}) {
                emit(w, StrictMath.toRadians(d + off));
            }
        }
        for (int i = 0; i < 600000; i++) {
            emit(w, (r.nextDouble() - 0.5) * 2 * scales[r.nextInt(scales.length)]);
        }
        for (int i = 0; i < 100000; i++) emit(w, StrictMath.toRadians(r.nextInt(360)));
        // next to multiples of pi/2, small and very large
        double pio2 = Math.PI / 2;
        double[] ks = {1, 2, 3, 4, 5, 7, 8, 16, 31, 32, 33, 100, 1000, 523598, 523599, 523600, 1e6, 1e9, 1e12, 1e15};
        for (double k : ks) {
            double x = k * pio2;
            for (int u = -4; u <= 4; u++) {
                double y = x; int up = Math.abs(u);
                for (int j = 0; j < up; j++) y = u > 0 ? Math.nextUp(y) : Math.nextDown(y);
                emit(w, y); emit(w, -y);
            }
        }
        for (int i = 0; i < 60000; i++) {
            double k = Math.floor(r.nextDouble() * Math.pow(10, 1 + r.nextInt(15)));
            double x = k * pio2;
            for (int j = 0; j < 3; j++) { emit(w, x); x = Math.nextUp(x); }
        }
        for (double x : new double[]{Double.MAX_VALUE, Math.nextUp(823549.6646987), 823549.6646987, Math.nextDown(823549.6646987), 1e22, 1e23, 5e-324})
            emit(w, x);
        w.close();
    }
    static void emit(PrintWriter w, double x) {
        w.println(Long.toHexString(Double.doubleToRawLongBits(x)) + " "
            + Long.toHexString(Double.doubleToRawLongBits(StrictMath.sin(x))) + " "
            + Long.toHexString(Double.doubleToRawLongBits(StrictMath.cos(x))));
    }
}
