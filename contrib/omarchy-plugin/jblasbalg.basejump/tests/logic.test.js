// Checks the widget's decisions without a compositor or a daemon.
//
// Model.js is a QML library (`.pragma library`), so it is read and evaluated
// here rather than required: the pragma is dropped and the module wrapped.
const fs = require("fs");
const path = require("path");

const source = fs.readFileSync(path.join(__dirname, "..", "Model.js"), "utf8")
  .replace(/^\s*\.pragma\s+library\s*$/m, "");
const Model = new Function(source + "\nreturn {isOnline, isBusy, isConfirming, stateLabel, glyph, nextVoice, parseStatus};")();

let failures = 0;
function check(name, condition) {
  if (condition) return;
  failures++;
  console.error("FAIL " + name);
}

const t = (key) => key;

// Every state the daemon can report maps to a label and a mark.
check("offline is not online", Model.isOnline("offline") === false);
check("idle is online", Model.isOnline("idle") === true);
check("busy only while working", Model.isBusy("thinking") && Model.isBusy("acting") && !Model.isBusy("idle"));
check("confirming only on confirm", Model.isConfirming("confirm") && !Model.isConfirming("idle"));
check("offline label", Model.stateLabel("offline", true, t) === "state.offline");
check("confirm label beats state", Model.stateLabel("confirm", true, t) === "state.confirm");
check("listening label", Model.stateLabel("listening", true, t) === "state.listening");
check("thinking label", Model.stateLabel("thinking", true, t) === "state.thinking");
check("acting label", Model.stateLabel("acting", true, t) === "state.acting");
check("paused label", Model.stateLabel("paused", true, t) === "state.paused");
check("unknown state reads idle", Model.stateLabel("whatever", true, t) === "state.idle");

// Listening off is announced, and beats every working state.
check("muted label", Model.stateLabel("idle", false, t) === "state.muted");
check("muted label beats confirm", Model.stateLabel("confirm", false, t) === "state.muted");
check("offline still wins when muted", Model.stateLabel("offline", false, t) === "state.offline");

// Muted outranks everything but offline; then confirm, standby, and the
// microphone that says it is listening.
check("confirm glyph", Model.glyph("confirm", false, true) === "󰋗");
check("standby glyph", Model.glyph("idle", true, true) === "󰋣");
check("listening glyph", Model.glyph("listening", false, true) === "󰍬");
check("idle glyph is a microphone", Model.glyph("idle", false, true) === "󰍬");
check("muted glyph", Model.glyph("idle", false, false) === "󰍭");
check("muted glyph beats confirm", Model.glyph("confirm", false, false) === "󰍭");
check("offline glyph", Model.glyph("offline", false, true) === "󰚩");
check("offline glyph beats muted", Model.glyph("offline", false, false) === "󰚩");

// The voice picker walks the list and wraps.
check("next voice", Model.nextVoice(["a", "b", "c"], "a") === "b");
check("next voice wraps", Model.nextVoice(["a", "b", "c"], "c") === "a");
check("unknown voice starts at the top", Model.nextVoice(["a", "b"], "zzz") === "a");
check("empty voices keep the current", Model.nextVoice([], "a") === "a");

// A watch line that is not a status object must not be mistaken for one.
check("parses a status line", Model.parseStatus('{"state":"idle"}').state === "idle");
check("rejects garbage", Model.parseStatus("not json") === null);
check("rejects an array", Model.parseStatus("[1,2]") === null);
check("rejects a bare string", Model.parseStatus('"hi"') === null);

if (failures > 0) {
  console.error(failures + " check(s) failed");
  process.exit(1);
}
console.log("all checks passed");
