import Foundation
import Testing
@testable import MenubarCore

private func quietReport() throws -> Report {
    try JSONDecoder().decode(Report.self, from: quietWireData())
}

@Test @MainActor func quietWireAuthorityAndDetails() throws {
    let report = try quietReport()
    #expect(report.statuses?["needs_you"] == 4)
    #expect(report.repos[0].status == "working")
    let block = RepoBlock(report.repos[0])
    #expect(block.status == "working") // Yellow row must not override the orange owner.
    #expect(block.header == "repo-u")
    #expect(block.step == nil)
    #expect(block.counts.map(\.text) == ["1 needs you", "1 working", "2 done"])
    #expect(block.rows[1].detail == "Plan: add hello.txt")
    #expect(block.rows[2].symbol == "✓")
    let model = MenubarModel()
    model.receive(.line(.report(report)))
    #expect(model.iconText == "ml ◆4")
    var json = try #require(JSONSerialization.jsonObject(with: quietWireData()) as? [String: Any])
    json["statuses"] = ["needs_you": 0, "stuck": 4]
    let zero = try JSONDecoder().decode(Report.self, from: JSONSerialization.data(withJSONObject: json))
    model.receive(.line(.report(zero)))
    #expect(model.iconText == "ml") // Do not fall back to waiting when the new count is zero.
}

private func quietWireData() throws -> Data {
    let root = URL(fileURLWithPath: #filePath).deletingLastPathComponent()
        .appendingPathComponent("../../../../fixtures/expected/phase29/menubar.json")
    return try Data(contentsOf: root)
}

@Test func quietTotalsAndHeight() {
    #expect(StatusCount.items(["needs_you": 1, "working": 1, "your_turn": 1, "idle": 2, "stuck": 1])
        .map(\.summary) == ["◆ 1 needs you", "● 1 working", "✓ 1 done", "◌ 2 idle", "! 1 stuck"])
    #expect(StatusCount.items(["working": 0, "idle": 2]).map(\.summary) == ["◌ 2 idle"])
    #expect(PopoverSizing.listHeight(content: 180, screen: 900, header: 30, footer: 70) == 180)
    #expect(PopoverSizing.listHeight(content: 600, screen: 900, header: 30, footer: 70) == 600)
    #expect(PopoverSizing.listHeight(content: 1200, screen: 900, header: 30, footer: 70) == 776)
    #expect(PopoverSizing.listHeight(content: 100, screen: 50, header: 30, footer: 70) == 0)
    #expect(PopoverSizing.listHeight(content: 0, screen: 900, header: 0, footer: 0) == 0)
}

@Test func mutedPaletteAndContrast() {
    let dark = BoardPalette(dark: true)
    #expect([BoardTint.working, .yourTurn, .needsYou, .stuck, .idle, .claude, .codex].map(dark.color)
        == [0xcb7f45, 0x76b08a, 0xd4bb6a, 0xd17f7a, 0x8b9099, 0xd3a283, 0x8fabcf])
    for mode in [false, true] {
        let palette = BoardPalette(dark: mode)
        for tint in [BoardTint.foreground, .dim, .claude, .codex, .working, .yourTurn, .needsYou, .stuck, .idle, .ended] {
            for background in [palette.background, palette.card, palette.selection] {
                #expect(contrast(palette.detail, background) >= 4.5)
                #expect(contrast(palette.color(tint), background) >= 4.5,
                        "mode dark=\(mode), tint=\(tint), background=\(background)")
            }
        }
    }
}

private func contrast(_ a: UInt32, _ b: UInt32) -> Double {
    func luminance(_ value: UInt32) -> Double {
        let channels = [16, 8, 0].map { shift -> Double in
            let c = Double((value >> shift) & 255) / 255
            return c <= 0.04045 ? c / 12.92 : pow((c + 0.055) / 1.055, 2.4)
        }
        return zip(channels, [0.2126, 0.7152, 0.0722]).map(*).reduce(0, +)
    }
    let x = luminance(a), y = luminance(b)
    return (max(x, y) + 0.05) / (min(x, y) + 0.05)
}

@Test func optionalWireFieldsAndChildDetails() throws {
    var json = try #require(JSONSerialization.jsonObject(with: quietWireData()) as? [String: Any])
    var repos = try #require(json["repos"] as? [[String: Any]])
    var rows = try #require(repos[0]["rows"] as? [[String: Any]])
    var child = rows[1]
    child["id"] = "child"
    child["match"] = "heuristic"
    child["harness"] = "codex"
    child["detail"] = "Child permission detail"
    rows[0]["children"] = [child]
    repos[0]["rows"] = rows
    repos[0]["name"] = "MixedCase"
    repos[0]["status"] = "future_status"
    repos[0]["step"] = ["id": "29.10", "title": "Menu bar layout", "more": 1]
    json["repos"] = repos
    func decode() throws -> Report {
        try JSONDecoder().decode(Report.self, from: JSONSerialization.data(withJSONObject: json))
    }
    let block = RepoBlock(try decode().repos[0])
    #expect(block.header == "MixedCase")
    #expect(block.step == "step 29.10 Menu bar layout +1")
    #expect(block.status == "future_status") // Unknown wire values must not trigger local ranking.
    #expect(block.rows[1].detail == "Child permission detail")
    #expect(block.rows[1].labelSuffix == " · “plan adding hello.txt” · likely")
    #expect(block.rows[1].action == .copy)
    for dark in [false, true] {
        let palette = BoardPalette(dark: dark)
        #expect(palette.blockStyle(block).outline == palette.line)
        #expect(!palette.blockStyle(block).dashed)
    }
    // Legacy JSON: every new field may be missing or explicitly null.
    for value: Any? in [nil, NSNull()] {
        json["statuses"] = value
        repos[0]["status"] = value
        repos[0]["statuses"] = value
        rows[0]["detail"] = value
        child["detail"] = value
        rows[0]["children"] = [child]
        repos[0]["rows"] = rows
        json["repos"] = repos
        let legacy = try decode()
        #expect(legacy.statuses == nil)
        #expect(legacy.repos[0].statuses == nil)
        #expect(legacy.repos[0].rows[0].detail == nil)
        #expect(legacy.repos[0].rows[0].children[0].detail == nil)
        #expect(RepoBlock(legacy.repos[0]).status == "needs_you")
    }
}

@Test func idleBoxIsDashedAndDoneIsGreen() throws {
    var repo = try quietReport().repos[0]
    repo.status = "idle"
    let block = RepoBlock(repo)
    for dark in [false, true] {
        let palette = BoardPalette(dark: dark)
        #expect(palette.blockStyle(block).dashed)
        #expect(palette.blockStyle(block).outline == (dark ? 0x5b616b : 0x9398a1))
    }
    let done = RowPresentation(id: "done", label: "claude · Done", phrase: "done · 3 min", state: "idle",
                               harness: "claude", opens: "app", status: "your_turn")
    #expect(done.symbol == "✓")
    #expect(done.tint == .yourTurn)
    #expect(done.action == .open("Open in app"))
}
