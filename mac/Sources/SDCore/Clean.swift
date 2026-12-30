import CoreGraphics
import Foundation
import JavaScriptCore

public struct CleanFinding: Decodable, Hashable {
    public let kind, label, detail: String
    public let removable: Bool
}

public struct CleanReport: Decodable {
    public let format: String
    public let findings: [CleanFinding]
    public let looked, notLooked: [String]
    enum CodingKeys: String, CodingKey { case format, findings, looked, notLooked = "not_looked" }
}

public struct PrivateArea: Decodable {
    public let rect: [Double]
    public let label: String
}

public struct CleanScan: Decodable {
    public let report: CleanReport
    public let faces: [[Double]]?
    public let facesNote: String?
    public let picture: Bool
    public let hidden: [PrivateArea]
    public let textNote: String?
    enum CodingKeys: String, CodingKey { case report, faces, facesNote = "faces_note", picture, hidden = "private", textNote = "text_note" }
}

public struct CoverPage: Codable, Hashable {
    public let page: Int
    public var rects: [[Double]]
}

public struct PlaceGroup: Codable, Hashable {
    public let word: String
    public let again: Bool
    public let places: [CoverPage]
}

public struct FoundPlaces: Codable, Hashable {
    public let words: [String]
    public let groups: [PlaceGroup]
    public let pages, read: Int
    public let more: Bool
    public let unread: [Int]
    public let inName: String?
    enum CodingKeys: String, CodingKey { case words, groups, pages, read, more, unread, inName = "in_name" }
}

public struct Area: Identifiable, Hashable {
    public let id = UUID()
    public var rect: [Double]
    public var face: Bool
    public var label: String
    public var page: Int
    public init(_ rect: [Double], face: Bool = false, label: String = "", page: Int = 0) {
        self.rect = rect; self.face = face; self.label = label; self.page = page
    }
    public var name: String { face ? "Face" : label.isEmpty ? "Area added by hand" : label }
    public func name(onPages: Bool) -> String { onPages ? "\(name) on page \(page + 1)" : name }
}

public let smallestArea = 0.005

public func moved(_ r: [Double], dx: Double, dy: Double) -> [Double] {
    [max(0, min(1 - r[2], r[0] + dx)), max(0, min(1 - r[3], r[1] + dy)), r[2], r[3]]
}

public func resized(_ r: [Double], dx: Double, dy: Double) -> [Double] {
    [r[0], r[1], max(smallestArea, min(1 - r[0], r[2] + dx)), max(smallestArea, min(1 - r[1], r[3] + dy))]
}

public func byPage(_ areas: [Area]) -> [CoverPage] {
    var out: [CoverPage] = []
    for a in areas {
        if let i = out.firstIndex(where: { $0.page == a.page }) { out[i].rects.append(a.rect) } else { out.append(CoverPage(page: a.page, rects: [a.rect])) }
    }
    return out
}

public struct CleanChoices {
    public var credentials = false
    public var keepMarkup = false
    public var notes = false
    public var faceStyle = "fill"
    public var wholeLines = false
    public var everyPage = false
    public init() {}
}

public func cleanAction(_ areas: [Area], _ c: CleanChoices, pdf: Bool) -> Action {
    func numbers(_ r: [Double]) -> JSON { .a(r.map { .n($0) }) }
    var a = act("clean", ["remove_credentials": .b(c.credentials), "keep_markup": .b(c.keepMarkup), "remove_notes": .b(c.notes), "boxes": .a([])])
    if !pdf {
        a["boxes"] = .a(areas.map { .o(["rect": numbers($0.rect), "style": .s($0.face ? c.faceStyle : "fill")]) })
        return a
    }
    if !areas.isEmpty {
        a["pages"] = .a(byPage(areas).map { .o(["page": .n(Double($0.page)), "rects": .a($0.rects.map(numbers))]) })
        a["whole_lines"] = .b(c.wholeLines)
    }
    if c.everyPage { a["every_page"] = .b(true) }
    return a
}

public struct PlaceWords: Decodable, Equatable {
    public struct Group: Decodable, Equatable { public let count: Int; public let pages: String }
    public let summary, words, more: String
    public let warnings: [String]
    public let groups: [Group]
}

public final class Sentences {
    public static let files = ["i18n-clean", "i18n-say", "i18n", "places", "boxes"]
    private let table: JSValue

    public init?(folder: URL) {
        guard let js = JSContext() else { return nil }
        var script = ""
        for name in Self.files {
            guard let part = try? String(contentsOf: folder.appendingPathComponent("\(name).js"), encoding: .utf8) else { return nil }
            for line in part.components(separatedBy: "\n") where !line.hasPrefix("import ") {
                script += (line.hasPrefix("export ") ? String(line.dropFirst(7)) : line) + "\n"
            }
        }
        script += """
        on = true;
        var rotae = {
          vietnamese: (s) => t(s),
          areas: (kinds) => summary(kinds.map(([label, face]) => ({ kind: kindOf(label, face) }))),
          found: (kinds, looked) => foundNote(kinds.map(([label, face]) => ({ kind: kindOf(label, face) })), looked),
          describe,
          nudge: (b, key, shift, resize) => nudge(b, key, { shift, resize }),
          centred,
          samePicture: () => SAME_PICTURE,
          places: (text) => {
            const f = JSON.parse(text);
            const w = wordList(f.words);
            return JSON.stringify({ summary: summaryOf(f), words: w.shown, more: w.more, warnings: warningsOf(f), groups: f.groups.map((g) => ({ count: countOf(g), pages: pagesOf(g) })) });
          },
        };
        rotae
        """
        var wrong = false
        js.exceptionHandler = { _, _ in wrong = true }
        guard let v = js.evaluateScript(script), !wrong, v.isObject else { return nil }
        table = v
    }

    private func ask(_ name: String, _ with: [Any]) -> JSValue? {
        table.context.exception = nil
        guard let v = table.invokeMethod(name, withArguments: with), !v.isUndefined, !v.isNull else { return nil }
        return v
    }
    private func kinds(_ areas: [Area]) -> [[Any]] { areas.map { [$0.label, $0.face] } }

    public func vietnamese(_ s: String) -> String { ask("vietnamese", [s])?.toString() ?? s }
    public func areas(_ a: [Area]) -> String { ask("areas", [kinds(a)])?.toString() ?? "" }
    public func found(_ a: [Area], looked: Bool) -> String { ask("found", [kinds(a), looked])?.toString() ?? "" }
    public func describe(_ name: String, _ r: [Double]) -> String { ask("describe", [name, r])?.toString() ?? name }
    public func nudge(_ r: [Double], _ key: String, shift: Bool, resize: Bool) -> [Double] {
        guard let n = ask("nudge", [r, key, shift, resize])?.toArray() as? [Double], n.count == 4 else { return r }
        return n
    }
    public func centred() -> [Double] { ask("centred", [])?.toArray() as? [Double] ?? [0.35, 0.4, 0.3, 0.2] }
    public func samePicture() -> String { ask("samePicture", [])?.toString() ?? "" }
    public func places(_ f: FoundPlaces) -> PlaceWords? {
        guard let d = try? JSONEncoder().encode(f), let s = ask("places", [String(decoding: d, as: UTF8.self)])?.toString() else { return nil }
        return try? JSONDecoder().decode(PlaceWords.self, from: Data(s.utf8))
    }
}
