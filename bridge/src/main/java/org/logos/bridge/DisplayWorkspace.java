// SPDX-License-Identifier: GPL-3.0-or-later
package org.logos.bridge;

import java.lang.invoke.MethodHandles;
import java.util.Map;
import java.util.concurrent.ConcurrentHashMap;
import org.nlogo.headless.HeadlessWorkspace;
import org.objectweb.asm.ClassWriter;
import org.objectweb.asm.MethodVisitor;
import org.objectweb.asm.Opcodes;

/**
 * NetLogo's headless workspace, made to tell the bridge when the model's code runs
 * {@code display}, so a run can show the world part way through an iteration (PROTOCOL.md,
 * {@code workspace.run}, "display"). NetLogo's window redraws the view there; run headless it
 * only updates HubNet's clients ({@code HeadlessWorkspace.requestDisplayUpdate}).
 *
 * <p>The workspace is a subclass of {@code HeadlessWorkspace} that overrides
 * {@code requestDisplayUpdate}. It is written as bytecode when first needed, with the ASM that
 * comes with NetLogo, because javac won't compile a subclass of that Scala class (it inherits
 * {@code exportAllPlots} from two traits, which the JVM accepts and Java's rules don't).
 */
public final class DisplayWorkspace {
    private DisplayWorkspace() {}

    private static final String NAME = "org/logos/bridge/DisplayWorkspace$Generated";
    private static final String SUPER = "org/nlogo/headless/HeadlessWorkspace";
    private static final String CONSTRUCTOR = "(Lorg/nlogo/agent/World;"
            + "Lorg/nlogo/nvm/PresentationCompilerInterface;Lorg/nlogo/api/RendererInterface;"
            + "Lorg/nlogo/api/AggregateManagerInterface;"
            + "Lorg/nlogo/workspace/HubNetManagerFactory;)V";
    private static final String DISPLAY = "org.nlogo.prim.etc._display";

    /** What each workspace's run does at a display; only workspaces with a run that listens. */
    private static final Map<Object, Runnable> HOOKS = new ConcurrentHashMap<>();

    private static Class<? extends HeadlessWorkspace> generated;

    /** A new workspace, as {@code HeadlessWorkspace.newInstance()} makes one. */
    static HeadlessWorkspace newInstance() {
        return HeadlessWorkspace.newInstance(type());
    }

    /** Sets what runs on NetLogo's job thread at each display of this workspace; null for nothing. */
    static void onDisplay(HeadlessWorkspace ws, Runnable hook) {
        if (hook == null) {
            HOOKS.remove(ws);
        } else {
            HOOKS.put(ws, hook);
        }
    }

    /** Called by the generated workspace after NetLogo's own {@code requestDisplayUpdate}. */
    public static void requested(Object workspace, boolean force) {
        if (!force || HOOKS.isEmpty()) {
            return;
        }
        Runnable hook = HOOKS.get(workspace);
        // tick and reset-ticks ask for an update too; a run sends its own frames after those.
        if (hook != null && calledByDisplay()) {
            hook.run();
        }
    }

    private static boolean calledByDisplay() {
        return StackWalker.getInstance().walk(
                frames -> frames.limit(5).anyMatch(f -> DISPLAY.equals(f.getClassName())));
    }

    private static synchronized Class<? extends HeadlessWorkspace> type() {
        if (generated == null) {
            try {
                generated = MethodHandles.lookup().defineClass(bytecode())
                        .asSubclass(HeadlessWorkspace.class);
            } catch (IllegalAccessException e) {
                throw new IllegalStateException("cannot define the bridge's workspace class", e);
            }
        }
        return generated;
    }

    private static byte[] bytecode() {
        ClassWriter cw = new ClassWriter(ClassWriter.COMPUTE_MAXS);
        cw.visit(Opcodes.V17, Opcodes.ACC_PUBLIC | Opcodes.ACC_SUPER, NAME, null, SUPER, null);

        // The constructor NetLogo's HeadlessWorkspace.newInstance fills in.
        MethodVisitor m = cw.visitMethod(Opcodes.ACC_PUBLIC, "<init>", CONSTRUCTOR, null, null);
        m.visitCode();
        for (int i = 0; i <= 5; i++) {
            m.visitVarInsn(Opcodes.ALOAD, i);
        }
        m.visitMethodInsn(Opcodes.INVOKESPECIAL, SUPER, "<init>", CONSTRUCTOR, false);
        m.visitInsn(Opcodes.RETURN);
        m.visitMaxs(0, 0);
        m.visitEnd();

        // requestDisplayUpdate(force): NetLogo's own, then DisplayWorkspace.requested(this, force).
        m = cw.visitMethod(Opcodes.ACC_PUBLIC, "requestDisplayUpdate", "(Z)V", null, null);
        m.visitCode();
        m.visitVarInsn(Opcodes.ALOAD, 0);
        m.visitVarInsn(Opcodes.ILOAD, 1);
        m.visitMethodInsn(Opcodes.INVOKESPECIAL, SUPER, "requestDisplayUpdate", "(Z)V", false);
        m.visitVarInsn(Opcodes.ALOAD, 0);
        m.visitVarInsn(Opcodes.ILOAD, 1);
        m.visitMethodInsn(Opcodes.INVOKESTATIC, "org/logos/bridge/DisplayWorkspace", "requested",
                "(Ljava/lang/Object;Z)V", false);
        m.visitInsn(Opcodes.RETURN);
        m.visitMaxs(0, 0);
        m.visitEnd();

        cw.visitEnd();
        return cw.toByteArray();
    }
}
