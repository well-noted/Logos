// Classroom experiments: a one-factor sweep made from a short form, instructor presets that
// pre-fill an experiment and lock sliders, the hypothesis, reasoning and answers saved with an
// experiment, the per-value summary of its runs with a chart, and the report.

export type { Preset } from "./logic";
export { presets, refreshPresets, More } from "./common";
export { SweepDoc } from "./sweep";
export { experimentFromPreset, PresetDoc, PresetsList } from "./presetdoc";
export { PresetNote, presetLock, presetRange, askUnlock } from "./instructor";
export { PartDoc, takeSnapshot, PartRunTools } from "./partdoc";
export { AutoText, NotesSection, SavedLine, ReportButton, SummaryView } from "./notes";
export { inAssignment, useStudentView, AssignmentPanel } from "./assignment";
export { MakeAssignmentDoc } from "./makeassignment";
export { checkSubmissionDialog, SubmissionDoc } from "./submission";
