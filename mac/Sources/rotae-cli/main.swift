// Rotae from a terminal or a script: the same actions and the same engine as the wheel.
//   rotae list <file>...                      what can be done to these files
//   rotae <action> [--set key=value] <file>...   do it; results are printed one per line
import Foundation
import SDCore

func die(_ m: String, _ code: Int32 = 2) -> Never { FileHandle.standardError.write(Data((m + "\n").utf8)); exit(code) }

var args = Array(CommandLine.arguments.dropFirst())
guard let verb = args.first, verb != "-h", verb != "--help" else {
    print("usage: rotae do \"under 10 MB, 720p\" <file>...      say it in your own words, English or Vietnamese\n       rotae plan \"keep pages 1-3\" <file>...     only says what the steps would be\n       rotae list <file>...\n       rotae <action> [--set key=value]... <file>...\n\nActions are named as `rotae list` prints them, e.g. convert/png, compress/strong, totals.")
    exit(0)
}
args.removeFirst()
var words: String?
var anyway = false
if verb == "do" || verb == "plan" {
    if args.first == "--anyway" { anyway = true; args.removeFirst() }
    guard let w = args.first else { die("which words? For example: rotae do \"under 10 MB, 720p\" talk.mp4") }
    words = w
    args.removeFirst()
}
var sets: [String: String] = [:], files: [String] = []
var i = 0
while i < args.count {
    if args[i] == "--set", i + 1 < args.count, let eq = args[i + 1].firstIndex(of: "=") {
        sets[String(args[i + 1][..<eq])] = String(args[i + 1][args[i + 1].index(after: eq)...]); i += 2
    } else { files.append(URL(fileURLWithPath: args[i]).standardizedFileURL.path); i += 1 }
}
guard !files.isEmpty else { die("no files given") }
for f in files where !FileManager.default.fileExists(atPath: f) { die("no such file: \(f)") }

// what is next to this program is what the app ships; nothing is looked up on PATH
let here = URL(fileURLWithPath: CommandLine.arguments[0]).resolvingSymlinksInPath().deletingLastPathComponent()
let engine = here.appendingPathComponent("sd-engine")
let tools: Set<String> = Set(["ffmpeg", "qpdf", "whisper-cli", "upx"].filter { n in ["/opt/homebrew/bin", "/usr/local/bin"].contains { FileManager.default.isExecutableFile(atPath: "\($0)/\(n)") } }.map { $0 == "whisper-cli" ? "whisper" : $0 }).union(["ondevice"])

func answers(_ more: [String: Any], _ paths: [String]) -> [EngineEvent] {
    let p = Process(), inp = Pipe(), out = Pipe()
    let tmp = FileManager.default.temporaryDirectory.appendingPathComponent("rotae-\(UUID().uuidString)", isDirectory: true)
    try? FileManager.default.createDirectory(at: tmp, withIntermediateDirectories: true)
    defer { try? FileManager.default.removeItem(at: tmp) }
    p.executableURL = engine
    p.environment = ["PATH": "/usr/bin:/bin:/usr/sbin:/sbin:/opt/homebrew/bin:/usr/local/bin", "HOME": NSHomeDirectory(), "TMPDIR": tmp.path + "/", "LANG": "en_US.UTF-8"]
    p.standardInput = inp; p.standardOutput = out; p.standardError = FileHandle.nullDevice
    do { try p.run() } catch { die("the engine is missing: \(engine.path)", 3) }
    var req: [String: Any] = ["v": 1, "paths": paths, "binDir": here.deletingLastPathComponent().appendingPathComponent("Frameworks").path, "unattended": false, "secrets": [String: String](), "settings": [String: String]()]
    req.merge(more) { $1 }
    if var d = try? JSONSerialization.data(withJSONObject: req) { d.append(10); try? inp.fileHandleForWriting.write(contentsOf: d) }
    let data = out.fileHandleForReading.readDataToEndOfFile()
    try? inp.fileHandleForWriting.close()
    p.waitUntilExit()
    return data.split(separator: 10).compactMap { EngineEvent.parse(Data($0)) }
}

func said(_ words: String) -> (String, Action) {
    let warn = { (s: String) in FileHandle.standardError.write(Data((s + "\n").utf8)) }
    guard let plan = answers(["verb": "plan", "words": words], files).compactMap(\.plan).first else { die("the engine stopped without an answer", 3) }
    let steps = plan.steps.enumerated().map { "\($0.offset + 1). \($0.element.label)" }
    if verb == "plan" { steps.forEach { print($0) } }
    plan.unknown.forEach { warn("Not understood: \($0)") }
    plan.problems.forEach(warn)
    if plan.steps.isEmpty && plan.unknown.isEmpty && plan.problems.isEmpty { warn("Nothing to do was found in \"\(words)\"") }
    guard plan.isSure || (anyway && plan.canRun) else { exit(2) }
    if verb == "plan" { exit(0) }
    steps.forEach(warn)
    let item = plan.item(for: words) { $0 }
    guard item.ask.isEmpty else {
        guard item.ask.allSatisfy({ $0.kind == "password" }) else { die("Which text? Write it in the words, for example: watermark \"Draft\"") }
        guard let secret = ProcessInfo.processInfo.environment["ROTAE_PASSWORD"], !secret.isEmpty else { die("This needs a password: put it in the ROTAE_PASSWORD variable first") }
        return (words, plan.action(password: secret))
    }
    return (words, plan.action)
}

/// Every action with the path that names it: "convert/png", "excel/workbook .xlsx".
func named(_ items: [MenuItem], _ prefix: String = "") -> [(String, MenuItem)] {
    items.flatMap { it -> [(String, MenuItem)] in
        let n = prefix + it.label.lowercased()
        return it.sub.isEmpty ? [(n, it)] : named(it.sub, n + "/")
    }
}
func picked() -> (String, Action) {
    let menu = buildMenu(files, apps: [], tools: tools)
    var seen = Set<String>()
    let all = named(menu.items + menu.extra).filter { $0.1.action != nil && seen.insert($0.0).inserted }

    if verb == "list" {
        for (n, it) in all { print(it.ask.isEmpty ? n : "\(n)  (--set \(it.ask.map { "\($0.key)=…" }.joined(separator: " --set ")))") }
        exit(0)
    }
    let want = verb.lowercased()
    let hits = all.filter { $0.0 == want }.isEmpty ? all.filter { $0.0.hasSuffix("/" + want) || $0.1.id == want } : all.filter { $0.0 == want }
    guard let (name, item) = hits.first else { die("no action called \(verb) for these files; try: rotae list <file>") }
    if hits.count > 1 { die("\(verb) could be: \(hits.map(\.0).joined(separator: ", "))") }
    guard var action = item.action else { die("\(name) only works in the app") }
    for f in item.ask { guard let v = sets[f.key] else { die("\(name) needs --set \(f.key)=…") }; action[f.key] = f.kind == "number" ? .n(Double(v) ?? 0) : .s(v) }
    if usesNetwork(action) { die("\(name) uses an online service: run it from the app, where its key is kept") }
    return (name, action)
}
let (_, action) = words.map(said) ?? picked()

var failed = false
for unit in isGroup(action) ? [files] : files.map({ [$0] }) {
    let events = answers(["action": (try? JSONSerialization.jsonObject(with: JSONEncoder().encode(action))) ?? [String: Any]()], unit)
    var ended = false
    for e in events {
        switch e.event {
        case "note": if let t = e.text { FileHandle.standardError.write(Data((t + "\n").utf8)) }
        case "clipboard": if let t = e.text, (e.outputs ?? []).isEmpty { print(t) }
        case "done": ended = true; (e.notes ?? []).forEach { FileHandle.standardError.write(Data(($0 + "\n").utf8)) }; (e.outputs ?? []).forEach { print($0) }
        case "error": ended = true; failed = true; FileHandle.standardError.write(Data("\(unit.map { ($0 as NSString).lastPathComponent }.joined(separator: ", ")): \(e.detail ?? e.code ?? "failed")\n".utf8))
        default: break
        }
    }
    if !ended { failed = true; FileHandle.standardError.write(Data("the engine stopped without an answer\n".utf8)) }
}
exit(failed ? 1 : 0)
