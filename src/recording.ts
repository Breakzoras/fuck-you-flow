// Playing a dictation's recording on the History page.
//
// The app kept every recording but had no way to hear it: the file sat in a
// hidden folder under a random name. The page now asks the backend for the
// bytes of one row's recording and plays them in place.

/** The kind of sound a file holds, read from its ending. The page hands this
 * to the player; endings the player cannot read get a plain fallback and end
 * in the "could not play" message, which points to Show in folder. */
const TYPES: Record<string, string> = {
  wav: "audio/wav",
  mp3: "audio/mpeg",
  m4a: "audio/mp4",
  mp4: "audio/mp4",
  aac: "audio/aac",
  flac: "audio/flac",
  ogg: "audio/ogg",
  opus: "audio/ogg",
  webm: "audio/webm",
  mkv: "video/x-matroska",
};

export function recordingType(path: string | null): string {
  const ending = (path ?? "").split(".").pop()?.toLowerCase() ?? "";
  return TYPES[ending] ?? "application/octet-stream";
}

/** The translation key for an error from playing or showing a recording.
 * The backend answers with a bare key for the cases it knows; anything else
 * is a real failure and gets the general message. */
export type RecordingError = "recording_gone" | "recording_too_big" | "recording_failed";

export function recordingErrorKey(err: unknown): RecordingError {
  const text = String(err);
  if (text.includes("recording_gone")) return "recording_gone";
  if (text.includes("recording_too_big")) return "recording_too_big";
  return "recording_failed";
}
