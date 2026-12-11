// Which model a chat is about. Chats are stored per folder, so several
// models in one folder share a list: the panel shows the open model's chats first, the others
// under their own heading with the model each was about, and says so when the chat showing is
// about another model. Apart from the components, so it can be tested.

export interface ChatSummary { id: string; title: string; updated: string; turns: number; modelFile?: string | null }

/** A path's last part: the file name a chat records. */
export function fileOf(path: string): string {
  return path.split(/[\\/]/).pop() ?? path;
}

/** The open model's chats, and the folder's chats about other models (or none recorded), each
 * in the order given (most recent first). */
export function groupChats<T extends ChatSummary>(list: T[], file: string): { mine: T[]; others: T[] } {
  const same = (s: T) => !!s.modelFile && s.modelFile.toLowerCase() === file.toLowerCase();
  return { mine: list.filter(same), others: list.filter((s) => !same(s)) };
}

/** The model a chat is about: recorded in the chat, else as the list worked it out; null when
 * neither knows. */
export function chatModel(chat: { id: string; modelFile?: string | null }, list: ChatSummary[]): string | null {
  return chat.modelFile ?? list.find((s) => s.id === chat.id)?.modelFile ?? null;
}

/** The note over a chat that isn't about the open model, or null when it is (or is empty, so
 * it becomes this model's with its first message). */
export function otherModelNote(about: string | null, file: string, hasItems: boolean): string | null {
  if (!hasItems || (about && about.toLowerCase() === file.toLowerCase())) return null;
  return about
    ? `This chat was about ${about}. What you send now is about ${file}.`
    : `Logos didn't record which model this chat was about. What you send now is about ${file}.`;
}
