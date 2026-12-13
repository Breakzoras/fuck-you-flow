import { test } from "node:test";
import assert from "node:assert/strict";
import { recordingErrorKey, recordingType } from "../src/recording.ts";

test("a kept dictation is a wav file and plays as one", () => {
  assert.equal(recordingType("C:\\Users\\someone\\AppData\\Local\\FuckYouFlow\\audio\\0c79.wav"), "audio/wav");
});

test("a transcribed sound file keeps its own kind, whatever the case of its ending", () => {
  assert.equal(recordingType("D:\\Music\\interview.MP3"), "audio/mpeg");
  assert.equal(recordingType("/home/someone/voice note.m4a"), "audio/mp4");
});

test("an ending the player does not know, or no path at all, gets the plain fallback", () => {
  assert.equal(recordingType("old.wma"), "application/octet-stream");
  assert.equal(recordingType(null), "application/octet-stream");
});

test("the backend's answers become the right message", () => {
  assert.equal(recordingErrorKey("recording_gone"), "recording_gone");
  assert.equal(recordingErrorKey(new Error("recording_too_big")), "recording_too_big");
  assert.equal(recordingErrorKey("The system cannot find the path specified. (os error 3)"), "recording_failed");
});
