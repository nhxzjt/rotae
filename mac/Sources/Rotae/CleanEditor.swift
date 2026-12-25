import AppKit
import SDCore
import SwiftUI

final class EngineQuestion {
    private let process = Process(), input = Pipe(), output = Pipe()
    private let scratch = FileManager.default.temporaryDirectory.appendingPathComponent("rotae-\(UUID().uuidString)", isDirectory: true)
    private var over = false

    init(_ verb: String, path: String, with more: [String: Any] = [:], answer: @escaping (EngineEvent?) -> Void) {
        try? FileManager.default.createDirectory(at: scratch, withIntermediateDirectories: true)
        process.executableURL = Jobs.shared.engine()
        process.environment = ["PATH": Tools.searchPath, "HOME": NSHomeDirectory(), "TMPDIR": scratch.path + "/", "LANG": "en_US.UTF-8"]
        process.standardInput = input; process.standardOutput = output; process.standardError = FileHandle.nullDevice
        guard (try? process.run()) != nil else {
            over = true
            try? FileManager.default.removeItem(at: scratch)
            DispatchQueue.main.async { answer(nil) }
            return
        }
        var ask: [String: Any] = ["v": 1, "verb": verb, "paths": [path], "binDir": Jobs.shared.binDir]
        ask.merge(more) { $1 }
        if var d = try? JSONSerialization.data(withJSONObject: ask) { d.append(10); try? input.fileHandleForWriting.write(contentsOf: d) }
        let running = process, out = output, temporary = scratch
        DispatchQueue.global(qos: .userInitiated).async { [weak self] in
            let all = out.fileHandleForReading.readDataToEndOfFile()
            running.waitUntilExit()
            kill(-running.processIdentifier, SIGKILL)
            try? FileManager.default.removeItem(at: temporary)
            let last = all.split(separator: 10).compactMap { EngineEvent.parse(Data($0)) }.last { !["hello", "progress", "claim"].contains($0.event) }
            DispatchQueue.main.async {
                guard let self, !self.over else { return }
                self.over = true
                answer(last)
            }
        }
    }

    func stop() {
        if over { return }
        over = true
        if process.isRunning { process.terminate() }
    }
    deinit { stop() }
}

final class CleanModel: ObservableObject {
    struct Trouble { var why, how, detail: String }
    let path: String
    let isPDF, isPicture: Bool
    @Published var areas: [Area] = []
    @Published var picked: UUID?
    @Published var choices = CleanChoices()
    @Published var scan: CleanScan?
    @Published var trouble: Trouble?
    @Published var picture: NSImage?
    @Published var page = 0
    @Published var pageCount = 0
    @Published var shown: [Int: NSImage] = [:]
    @Published var searching = false
    @Published var searchFailed: String?
    @Published var found: FoundPlaces?
    @Published var hints: [[Double]] = []
    @Published var touched = false
    @Published var foundNote = ""
    private var turn = 0
    private var looks: [PlaceGroup: Int] = [:]
    private var scanning, searchingFor: EngineQuestion?
    private var loading: [Int: EngineQuestion] = [:]

    init(path: String) {
        self.path = path
        let e = extOf(path)
        isPDF = e == "pdf"
        isPicture = ["jpg", "jpeg", "png", "webp"].contains(e)
    }
    deinit { stop() }

    func stop() {
        turn += 1
        scanning?.stop(); searchingFor?.stop(); loading.values.forEach { $0.stop() }
    }

    func begin() {
        guard scanning == nil else { return }
        if isPicture { picture = loadUpright(path) }
        if isPDF { show(0) }
        scanning = EngineQuestion("clean_scan", path: path) { [weak self] e in self?.scanned(e) }
    }

    private func reason(_ e: EngineEvent?) -> Trouble {
        let x = explain(e?.code ?? "crashed")
        return Trouble(why: x.why, how: x.how, detail: e?.detail ?? "")
    }

    private func scanned(_ e: EngineEvent?) {
        guard let s = e?.scan else { trouble = reason(e); return }
        scan = s
        if isPDF { return }
        let auto = s.hidden.map { Area($0.rect, label: $0.label) } + (s.faces ?? []).map { Area($0, face: true) }
        areas = auto + areas
        if s.picture { foundNote = Words.all?.found(auto, looked: s.faces != nil || !s.hidden.isEmpty) ?? "" }
    }

    func show(_ i: Int) {
        page = i; hints = []
        guard shown[i] == nil, loading[i] == nil else { return }
        loading[i] = EngineQuestion("pdf_page", path: path, with: ["page": i]) { [weak self] e in
            guard let self else { return }
            loading[i] = nil
            guard let all = e?.pages else { if trouble == nil { trouble = reason(e) }; return }
            pageCount = all.count
            if all.indices.contains(i), let comma = all[i].firstIndex(of: ","), let d = Data(base64Encoded: String(all[i][all[i].index(after: comma)...])) { shown[i] = NSImage(data: d) }
        }
    }

    var ready: Bool { scan != nil && trouble == nil }
    var stage: NSImage? { isPDF ? shown[page] : picture }
    func here(_ a: Area) -> Bool { !isPDF || a.page == page }

    @discardableResult
    func add(_ r: [Double]) -> UUID {
        let a = Area(r, page: page)
        areas.append(a); picked = a.id; changed()
        return a.id
    }
    func remove(_ id: UUID) {
        areas.removeAll { $0.id == id }
        if picked == id { picked = nil }
        changed()
    }
    func place(_ id: UUID, _ r: [Double]) { if let i = areas.firstIndex(where: { $0.id == id }) { areas[i].rect = r } }
    func cover(_ groups: [PlaceGroup]) {
        for g in groups { for p in g.places { areas += p.rects.map { Area($0, page: p.page) } } }
        changed()
    }
    func look(at g: PlaceGroup) {
        guard !g.places.isEmpty else { return }
        let next = ((looks[g] ?? -1) + 1) % g.places.count
        looks[g] = next
        show(g.places[next].page)
        hints = g.places[next].rects
    }

    func changed() {
        touched = true
        guard isPDF else { return }
        turn += 1
        let mine = turn
        searchingFor?.stop(); searchingFor = nil
        hints = []; found = nil; searchFailed = nil; looks = [:]
        searching = !areas.isEmpty
        if areas.isEmpty { return }
        DispatchQueue.main.asyncAfter(deadline: .now() + 0.3) { [weak self] in
            guard let self, turn == mine else { return }
            let pages = byPage(areas).map { ["page": $0.page, "rects": $0.rects] as [String: Any] }
            searchingFor = EngineQuestion("clean_elsewhere", path: path, with: ["pages": pages]) { [weak self] e in
                guard let self, turn == mine else { return }
                searching = false
                if let f = e?.places { found = f } else { searchFailed = e?.detail ?? "" }
            }
        }
    }

    var action: Action { cleanAction(areas, choices, pdf: isPDF) }
}

struct CleanEditor: View {
    let path: String; let close: () -> Void
    @StateObject private var m: CleanModel
    @State private var zoom = 1.0
    @State private var base = 1.0
    @State private var drawing: CGRect?
    @FocusState private var focus: UUID?

    init(path: String, model: CleanModel? = nil, close: @escaping () -> Void) {
        self.path = path; self.close = close
        _m = StateObject(wrappedValue: model ?? CleanModel(path: path))
    }

    var body: some View {
        HStack(spacing: 0) {
            GeometryReader { g in
                if let img = m.stage {
                    let fit = min((g.size.width - 40) / img.size.width, (g.size.height - 40) / img.size.height) * zoom
                    let size = CGSize(width: img.size.width * fit, height: img.size.height * fit)
                    ScrollView([.horizontal, .vertical]) {
                        stage(img, size).frame(width: max(size.width + 40, g.size.width), height: max(size.height + 40, g.size.height))
                    }.gesture(MagnificationGesture().onChanged { zoom = max(0.2, min(8, base * $0)) }.onEnded { _ in base = zoom })
                } else {
                    Text(stageText).multilineTextAlignment(.center).foregroundStyle(.secondary).padding(40).frame(maxWidth: .infinity, maxHeight: .infinity)
                }
            }.background(Color.black.opacity(0.25))
            Divider()
            VStack(spacing: 0) {
                ScrollView { panel.padding(14).frame(maxWidth: .infinity, alignment: .leading) }
                Divider()
                HStack {
                    if m.stage != nil {
                        Button("−") { zoom = max(0.2, zoom / 1.25); base = zoom }.accessibilityLabel(T("Zoom out"))
                        Text("\(Int(zoom * 100))%").monospacedDigit()
                        Button("+") { zoom = min(8, zoom * 1.25); base = zoom }.accessibilityLabel(T("Zoom in"))
                    }
                    EditorBar(dirty: m.touched, canSave: m.ready, close: close) { Jobs.shared.queue([path], m.action, title: "Cleaning") }
                }.padding(.leading, 14)
            }.frame(width: 340)
        }
        .onAppear { m.begin() }
        .onDisappear { m.stop() }
    }

    private var stageText: String {
        if let t = m.trouble { return T(t.why) }
        if m.isPDF || m.isPicture { return T(m.isPicture && m.scan != nil ? "This picture couldn't be read." : "Loading…") }
        return TC("Nothing to preview: the details below are read from the file itself.")
    }

    private func stage(_ img: NSImage, _ size: CGSize) -> some View {
        ZStack(alignment: .topLeading) {
            Image(nsImage: img).resizable().frame(width: size.width, height: size.height).background(Color.white).accessibilityHidden(true)
            Color.clear.frame(width: size.width, height: size.height).contentShape(Rectangle())
                .onTapGesture { m.picked = nil; focus = nil }
                .gesture(DragGesture(minimumDistance: 2).onChanged { drawing = between($0.startLocation, $0.location, size) }.onEnded { _ in
                    if let d = drawing, d.width > smallestArea, d.height > smallestArea { focus = m.add([d.minX, d.minY, d.width, d.height]) }
                    drawing = nil
                })
            ForEach(Array(m.hints.enumerated()), id: \.offset) { _, h in
                RoundedRectangle(cornerRadius: 2).stroke(Store.shared.accent, style: StrokeStyle(lineWidth: 2, dash: [5, 3]))
                    .frame(width: h[2] * size.width + 6, height: h[3] * size.height + 6).offset(x: h[0] * size.width - 3, y: h[1] * size.height - 3).allowsHitTesting(false).accessibilityHidden(true)
            }
            ForEach(m.areas.filter(m.here)) { a in
                AreaBox(m: m, area: a, size: size, focus: $focus)
            }
            if let d = drawing {
                Rectangle().fill(.black.opacity(0.7)).frame(width: d.width * size.width, height: d.height * size.height).offset(x: d.minX * size.width, y: d.minY * size.height).allowsHitTesting(false)
            }
        }.frame(width: size.width, height: size.height, alignment: .topLeading)
    }

    private func between(_ a: CGPoint, _ b: CGPoint, _ s: CGSize) -> CGRect {
        let x0 = max(0, min(a.x, b.x) / s.width), y0 = max(0, min(a.y, b.y) / s.height), x1 = min(1, max(a.x, b.x) / s.width), y1 = min(1, max(a.y, b.y) / s.height)
        return CGRect(x: x0, y: y0, width: max(0, x1 - x0), height: max(0, y1 - y0))
    }

    private func head(_ s: String) -> some View { Text(TC(s)).font(.headline).accessibilityAddTraits(.isHeader) }
    private func small(_ s: String) -> some View { Text(TC(s)).font(.caption).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true) }
    private func warning(_ s: String) -> some View {
        Label { Text(TC(s)).fixedSize(horizontal: false, vertical: true) } icon: { Image(systemName: "exclamationmark.triangle.fill").foregroundStyle(.orange) }.font(.callout)
    }
    private func option(_ s: String, _ b: Binding<Bool>) -> some View {
        Toggle(isOn: Binding(get: { b.wrappedValue }, set: { b.wrappedValue = $0; m.touched = true })) { Text(TC(s)).fixedSize(horizontal: false, vertical: true) }
    }

    @ViewBuilder private var panel: some View {
        VStack(alignment: .leading, spacing: 18) {
            if let t = m.trouble {
                VStack(alignment: .leading, spacing: 6) {
                    warning(t.why)
                    small(t.how)
                    if !t.detail.isEmpty { Text(TC(t.detail)).font(.caption).textSelection(.enabled).fixedSize(horizontal: false, vertical: true) }
                }
            }
            if m.isPDF || m.isPicture { areas }
            if m.isPDF { wholePDF }
            details
        }
    }

    @ViewBuilder private var details: some View {
        VStack(alignment: .leading, spacing: 8) {
            head("What this file gives away")
            if let s = m.scan {
                if s.report.findings.isEmpty { Text(TC("Nothing found that Clean can see in the file’s details.")).fixedSize(horizontal: false, vertical: true) }
                ForEach(Array(s.report.findings.enumerated()), id: \.offset) { _, f in
                    VStack(alignment: .leading, spacing: 1) {
                        Text(TC(f.label)).fontWeight(.medium)
                        Text(f.detail).font(.caption).foregroundStyle(.secondary).textSelection(.enabled).fixedSize(horizontal: false, vertical: true)
                        if !f.removable { Text(TC("(stays in the copy)")).font(.caption).foregroundStyle(.orange) }
                    }.accessibilityElement(children: .combine)
                }
                if s.report.findings.contains(where: { $0.kind == "credentials" }) { option("Also remove Content Credentials (who made or changed the picture, signed)", $m.choices.credentials) }
                let marks = s.report.findings.filter { $0.kind == "markup" }
                if !marks.isEmpty {
                    option("Keep drawings, stamps and notes (signatures and filled-in pages are made with them)", $m.choices.keepMarkup)
                    small("(\(marks.map(firstWord).joined(separator: " + ")) on the pages)")
                }
                let notes = s.report.findings.filter { $0.kind == "notes" }
                if !notes.isEmpty { option("Also remove " + notes.map { "\($0.label.lowercased()) (\(firstWord($0)))" }.joined(separator: " and "), $m.choices.notes) }
                small("Clean shows what it can find and never claims to have found everything. The copy is read again after saving by a second check and is only kept if nothing you chose to remove is left.")
                DisclosureGroup(TC("Looked into:")) { list(s.report.looked) }
                DisclosureGroup(TC("Not looked into:")) { list(s.report.notLooked) }
            } else if m.trouble == nil {
                HStack { ProgressView().controlSize(.small); Text(TC("Looking…")).foregroundStyle(.secondary) }
            }
        }
    }
    private func firstWord(_ f: CleanFinding) -> String { f.detail.components(separatedBy: " ").first ?? "" }
    private func list(_ all: [String]) -> some View {
        VStack(alignment: .leading, spacing: 3) { ForEach(all, id: \.self) { small("• " + TC($0)) } }.frame(maxWidth: .infinity, alignment: .leading).padding(.top, 4)
    }

    @ViewBuilder private var areas: some View {
        VStack(alignment: .leading, spacing: 8) {
            head("Areas to cover")
            if m.isPDF, m.pageCount > 1 {
                HStack {
                    Button { m.show(max(0, m.page - 1)) } label: { Image(systemName: "chevron.left") }.disabled(m.page == 0).accessibilityLabel(T("Previous page"))
                    Picker(T("Page"), selection: Binding(get: { m.page }, set: { m.show($0) })) { ForEach(0..<m.pageCount, id: \.self) { Text(TC("Page \($0 + 1)")).tag($0) } }.labelsHidden()
                    Button { m.show(min(m.pageCount - 1, m.page + 1)) } label: { Image(systemName: "chevron.right") }.disabled(m.page >= m.pageCount - 1).accessibilityLabel(T("Next page"))
                }
            }
            Text(TC(Words.all?.areas(m.areas) ?? "")).foregroundStyle(.secondary)
            if m.isPicture, let s = m.scan {
                if let f = s.faces { small(f.isEmpty ? "No faces found. Rotae can miss faces; look at the picture yourself." : "\(f.count) face\(f.count == 1 ? "" : "s") found. Check every box: Rotae can miss faces and can box things that are not faces.") } else if let n = s.facesNote { small(n) }
                if let n = s.textNote { small(n) }
                if !m.foundNote.isEmpty { small(m.foundNote) }
            }
            small(m.isPDF
                ? "Drag on the page over what to cover, or press the button. A page with an area becomes a picture in the copy, and so does a page that shares something under an area with it: their words cannot be searched any more. Click one to select it: Delete removes it, arrow keys move it, Alt with arrow keys or the corner resizes it."
                : "Drag on the picture to add an area, or press the button. Click one to select it: Delete removes it, arrow keys move it, Alt with arrow keys or the corner resizes it.")
            Button(TC("Add an area")) { focus = m.add(Words.all?.centred() ?? [0.35, 0.4, 0.3, 0.2]) }.disabled(m.stage == nil)
            ForEach(Array(m.areas.enumerated()), id: \.element.id) { i, a in
                let name = a.name(onPages: m.isPDF)
                HStack {
                    Button(TC("\(i + 1). \(name)")) { if m.isPDF { m.show(a.page) }; m.picked = a.id; focus = a.id }.buttonStyle(.link).lineLimit(1)
                    Spacer()
                    Button(T("Remove")) { m.remove(a.id) }.buttonStyle(.link).accessibilityLabel(TC("Remove area \(i + 1), \(name)"))
                }.font(.callout)
            }
            if m.isPicture, m.areas.contains(where: \.face) {
                Picker(TC("Faces:"), selection: Binding(get: { m.choices.faceStyle }, set: { m.choices.faceStyle = $0; m.touched = true })) {
                    Text(TC("Solid (cannot be undone)")).tag("fill")
                    Text(TC("Mosaic (can sometimes be partly undone)")).tag("mosaic")
                    Text(TC("Blur (can sometimes be partly undone)")).tag("blur")
                }
            }
            if m.isPDF { places }
        }
    }

    @ViewBuilder private var places: some View {
        if m.searching { HStack { ProgressView().controlSize(.small); Text(TC("Looking for other places…")).foregroundStyle(.secondary) } }
        if let why = m.searchFailed {
            warning("The search for other places failed. Look at the other pages yourself.")
            if !why.isEmpty { small(why) }
        }
        if let f = m.found, let w = Words.all?.places(f) {
            VStack(alignment: .leading, spacing: 8) {
                if !w.words.isEmpty { Text("\(TC("Looked for:")) \(w.words) \(w.more.isEmpty ? "" : TC(w.more))").font(.callout).fixedSize(horizontal: false, vertical: true) }
                Text(TC(w.summary)).fontWeight(.medium).fixedSize(horizontal: false, vertical: true)
                ForEach(Array(zip(f.groups, w.groups).enumerated()), id: \.offset) { _, pair in
                    let g = pair.0, said = pair.1
                    HStack(alignment: .firstTextBaseline) {
                        VStack(alignment: .leading, spacing: 1) {
                            Text(g.again ? TC("The same picture or drawing") : g.word).fontWeight(.medium).lineLimit(2)
                            Text(TC("\(said.count) on page(s) \(said.pages)")).font(.caption).foregroundStyle(.secondary)
                        }
                        Spacer()
                        Button(TC("Go to")) { m.look(at: g) }.accessibilityLabel(TC(g.again ? "Go to the same picture or drawing" : "Go to \(g.word)"))
                        Button(TC("Cover")) { m.cover([g]) }.accessibilityLabel(TC(g.again ? "Cover the same picture or drawing" : "Cover \(g.word)"))
                    }.controlSize(.small)
                }
                if !f.groups.isEmpty { Button(TC("Cover all of them")) { m.cover(f.groups) } }
                ForEach(w.warnings, id: \.self) { warning($0) }
                small(Words.all?.samePicture() ?? "")
            }
        }
    }

    @ViewBuilder private var wholePDF: some View {
        VStack(alignment: .leading, spacing: 8) {
            head("Length")
            option("Cover whole lines", $m.choices.wholeLines)
            small("A black bar is as wide as what it covers, so the space it takes shows. Choose this when somebody could guess from a short list of names: the bar then goes from edge to edge of the page.")
        }
        VStack(alignment: .leading, spacing: 8) {
            head("Whole file")
            option("Turn every page into a picture", $m.choices.everyPage)
            small("The safest choice: nothing of the old file is left in the copy but what can be seen. No page can be searched or copied from any more.")
        }
    }
}

struct AreaBox: View {
    @ObservedObject var m: CleanModel
    let area: Area, size: CGSize
    var focus: FocusState<UUID?>.Binding
    @State private var start: [Double]?

    private var picked: Bool { m.picked == area.id }
    private var name: String { area.name(onPages: m.isPDF) }
    private var edge: Color { picked ? Store.shared.accent : Color.white.opacity(0.7) }

    private var cover: some View {
        Rectangle().fill(Color.black.opacity(picked ? 0.72 : 0.82))
            .overlay(Rectangle().strokeBorder(edge, lineWidth: picked ? 2 : 1))
            .overlay(alignment: .topLeading) { if picked { tag } }
            .frame(width: max(2, area.rect[2] * size.width), height: max(2, area.rect[3] * size.height))
            .contentShape(Rectangle())
            .gesture(DragGesture(minimumDistance: 0, coordinateSpace: .global).onChanged { drag($0, resize: false) }.onEnded(end))
            .overlay(alignment: .bottomTrailing) { if picked { grip } }
    }
    private var tag: some View {
        Text(TC(area.name)).font(.caption2).foregroundStyle(Color.white).padding(.horizontal, 4).padding(.vertical, 1)
            .background(Store.shared.accent, in: RoundedRectangle(cornerRadius: 3)).fixedSize().offset(y: -17).allowsHitTesting(false)
    }
    private var grip: some View {
        Circle().fill(Color.white).overlay(Circle().stroke(Color.black.opacity(0.5))).frame(width: 11, height: 11).padding(6).contentShape(Rectangle()).offset(x: 11, y: 11)
            .gesture(DragGesture(minimumDistance: 0, coordinateSpace: .global).onChanged { drag($0, resize: true) }.onEnded(end))
    }

    var body: some View {
        cover
            .focusable().focused(focus, equals: area.id).focusEffectDisabled()
            .onKeyPress(phases: [.down, .repeat], action: key)
            .accessibilityElement(children: .ignore)
            .accessibilityLabel(TC(Words.all?.describe(name, area.rect) ?? name))
            .accessibilityAddTraits(.isButton)
            .accessibilityAction(named: Text(T("Remove"))) { m.remove(area.id) }
            .offset(x: area.rect[0] * size.width, y: area.rect[1] * size.height)
    }

    private func drag(_ v: DragGesture.Value, resize: Bool) {
        if start == nil { start = area.rect; m.picked = area.id; focus.wrappedValue = area.id }
        guard let from = start else { return }
        let dx = v.translation.width / size.width, dy = v.translation.height / size.height
        m.place(area.id, resize ? resized(from, dx: dx, dy: dy) : moved(from, dx: dx, dy: dy))
    }
    private func end(_ v: DragGesture.Value) {
        let was = start
        start = nil
        if was != area.rect { m.changed() }
    }
    private func key(_ p: KeyPress) -> KeyPress.Result {
        let pressed = p.key.character
        if [KeyEquivalent.delete.character, KeyEquivalent.deleteForward.character].contains(pressed) { m.remove(area.id); return .handled }
        let arrows: [Character: String] = [KeyEquivalent.leftArrow.character: "ArrowLeft", KeyEquivalent.rightArrow.character: "ArrowRight", KeyEquivalent.upArrow.character: "ArrowUp", KeyEquivalent.downArrow.character: "ArrowDown"]
        guard let arrow = arrows[pressed], let words = Words.all else { return .ignored }
        m.place(area.id, words.nudge(area.rect, arrow, shift: p.modifiers.contains(.shift), resize: p.modifiers.contains(.option)))
        m.changed()
        return .handled
    }
}
