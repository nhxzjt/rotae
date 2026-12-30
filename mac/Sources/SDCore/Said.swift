import Foundation

public struct SaidPlan: Decodable {
    public struct Step: Decodable {
        public let label: String
        public let action: Action
        public let ask: String?
    }
    public let steps: [Step]
    public let unknown: [String]
    public let problems: [String]

    public var isSure: Bool { !steps.isEmpty && unknown.isEmpty && problems.isEmpty }
    public var canRun: Bool { !steps.isEmpty && problems.isEmpty }

    public var action: Action {
        steps.count == 1 ? steps[0].action : act("chain", ["steps": .a(steps.map { .o($0.action) })])
    }

    public func action(password: String) -> Action {
        let filled = steps.map { s in s.ask == "password" ? s.action.merging(["password": .s(password)]) { $1 } : s.action }
        return filled.count == 1 ? filled[0] : act("chain", ["steps": .a(filled.map { .o($0) })])
    }

    public func item(for words: String, translated: (String) -> String) -> MenuItem {
        var it = MenuItem(steps.map { translated($0.label) }.joined(separator: " — "), "text.bubble", title: words, action: action, id: "in-your-words")
        it.ask = steps.enumerated().compactMap { i, s in
            guard let key = s.ask else { return nil }
            let secret = key == "password", op = s.action["op"]?.string ?? ""
            return AskField(key: steps.count == 1 ? key : "\(i).\(key)", label: secret ? "Password" : "Watermark text", kind: secret ? "password" : "text", confirm: ["protect", "encrypt"].contains(op))
        }
        return it
    }
}
