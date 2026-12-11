// SPDX-License-Identifier: GPL-3.0-or-later

import java.io.Writer;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import org.nlogo.core.Model;
import org.nlogo.fileformat.FileFormat;
import org.nlogo.fileformat.NLogoAnyLoader;
import org.nlogo.headless.HeadlessWorkspace;
import scala.util.Try;

/**
 * Saves a model the way NetLogo 7.0.4 does, for the export's round trip:
 * reads {@code args[0]} with NetLogo's model loader and writes it to {@code args[1]} with its
 * {@code .nlogox} writer, the reader and writer the bridge's {@code model.convertLegacy} uses.
 * The round trip asks whether a model NetLogo saves keeps the comments an export put in its
 * code, so the model goes through NetLogo's own reading and writing, not Logos's.
 *
 * <p>Run with the JDK's source launcher and NetLogo's jar:
 * {@code java -cp "<NetLogo>/app/netlogo-7.0.4.jar" SaveModel.java IN.nlogox OUT.nlogox}.
 */
public final class SaveModel {
    public static void main(String[] args) throws Exception {
        HeadlessWorkspace ws = HeadlessWorkspace.newInstance();
        try {
            NLogoAnyLoader loader = FileFormat.standardAnyLoader(true, ws, true);
            Try<Model> read = loader.readModel(Path.of(args[0]).toUri());
            if (read.isFailure()) {
                throw new RuntimeException("cannot read " + args[0], read.failed().get());
            }
            Try<String> text = loader.sourceString(read.get(), "nlogox");
            if (text.isFailure()) {
                throw new RuntimeException("cannot write the model", text.failed().get());
            }
            try (Writer w = Files.newBufferedWriter(Path.of(args[1]), StandardCharsets.UTF_8)) {
                w.write(text.get());
            }
        } finally {
            ws.dispose();
        }
    }
}
