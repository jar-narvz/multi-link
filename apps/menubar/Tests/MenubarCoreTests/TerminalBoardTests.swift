import Foundation
import Testing
@testable import MenubarCore

private func terminalRepo(_ rows: [[String: Any]]) throws -> Repository {
    try JSONDecoder().decode(Repository.self, from: JSONSerialization.data(withJSONObject: [
        "repo": "/repo", "name": "repo", "tier": "busy", "last_activity": "now",
        "status": "working", "statuses": ["working": 7], "rows": rows,
    ]))
}

private func terminalRow(_ id: String, status: String, tool: String = "claude",
                         children: [[String: Any]] = []) -> [String: Any] {
    ["id": id, "section": "recent", "harness": tool, "label": "Full title \(id)",
     "status": status, "state": "finished", "phrase": "done 1:32am", "openable": true,
     "opens": "app", "children": children, "handoffs": [], "match": "exact"]
}

@Test func terminalFoldsOnlyEndedAndKeepsChildrenByTheirParent() throws {
    let parent = terminalRow("parent", status: "working", children: [
        terminalRow("old", status: "ended", tool: "codex"),
        terminalRow("live", status: "working", tool: "codex"),
    ])
    let block = RepoBlock(try terminalRepo([parent, terminalRow("ended", status: "ended"),
        terminalRow("done", status: "your_turn", tool: "codex"),
        terminalRow("idle", status: "idle"), terminalRow("need", status: "needs_you"),
        terminalRow("stuck", status: "stuck"), terminalRow("unknown", status: "unknown")]))
    #expect(block.items.compactMap(\.session).map(\.id) == ["parent", "live", "done", "idle", "need", "stuck", "unknown"])
    #expect(block.items.map(\.text) == ["Full title parent", "", "1 codex run finished, last 1:32am",
        "Full title done", "Full title idle", "Full title need", "Full title stuck", "Full title unknown",
        "1 other session ended"])
    #expect(block.items.filter { $0.session == nil }.allSatisfy { $0.action == nil })
    #expect(block.counts.map(\.text) == ["7 working"])
}

@Test func terminalFoldLastUsesWireTimestampAndOmitsUnavailableTime() throws {
    var first = terminalRow("first", status: "ended", tool: "codex")
    first["status_since"] = "2026-12-29T23:32:00.000Z"; first["phrase"] = "done 11:32pm"
    var last = terminalRow("last", status: "ended", tool: "codex")
    last["status_since"] = "2026-12-30T01:32:00.000Z"
    let block = RepoBlock(try terminalRepo([terminalRow("p", status: "idle", children: [last, first]),
        terminalRow("e1", status: "ended"), terminalRow("e2", status: "ended")]))
    #expect(block.items.map(\.text) == ["Full title p", "2 codex runs finished, last 1:32am", "2 other sessions ended"])
    first.removeValue(forKey: "status_since"); last.removeValue(forKey: "status_since")
    let unknown = RepoBlock(try terminalRepo([terminalRow("p", status: "idle", children: [first, last])]))
    #expect(unknown.items.last?.text == "2 codex runs finished")
    first["phrase"] = "done · 3 min"
    let noTime = RepoBlock(try terminalRepo([terminalRow("p", status: "idle", children: [first])]))
    #expect(noTime.items.last?.text == "1 codex run finished")
}

@Test func terminalColumnsReservePhraseAndMarkTimeMatches() throws {
    var child = terminalRow("kid", status: "working", tool: "codex"); child["match"] = "heuristic"
    let block = RepoBlock(try terminalRepo([terminalRow("p", status: "needs_you", children: [child])]))
    #expect(block.items.compactMap(\.session).map(\.title) == ["Full title p", "likely · time match"])
    #expect(block.items.compactMap(\.session).map(\.toolColumn) == ["claude", "└ codex"])
    #expect(block.rows[1].phrase == "done 1:32am") // Wire phrasing is never rewritten from state.
    let columns = TerminalColumns.row(width: 386, phrase: 108)
    #expect(columns.glyph == 16); #expect(columns.tool == 56)
    #expect(columns.title == 198); #expect(columns.phrase == 108)
    #expect(columns.titleInset == 0)
    let childColumns = TerminalColumns.row(width: 386, phrase: 108, child: true)
    #expect(childColumns.titleInset == 8)
    #expect(childColumns.title == 198)
    let narrow = TerminalColumns.row(width: 100, phrase: 108)
    #expect(narrow.title == 0); #expect(narrow.phrase == 108)
    let full = TerminalColumns.header(width: 386, name: 72, step: 65, counts: 180)
    #expect(!full.countsBelow); #expect(full.name == 72); #expect(full.step == 65)
    let squeezed = TerminalColumns.header(width: 240, name: 100, step: 65, counts: 130)
    #expect(!squeezed.countsBelow); #expect(squeezed.name == 100); #expect(squeezed.step == 0)
    let wrapped = TerminalColumns.header(width: 240, name: 100, step: 65, counts: 230)
    #expect(wrapped.countsBelow); #expect(wrapped.name == 100); #expect(wrapped.step == 65)
}

@Test func terminalPaletteMatchesVariantB() {
    for dark in [false, true] {
        let p = BoardPalette(dark: dark)
        #expect(PopoverSizing.width == 432)
        #expect(p.background == (dark ? 0x0e1014 : 0xfbfbfa))
        #expect(p.foreground == (dark ? 0xd7dae0 : 0x242428))
        #expect(p.dim == (dark ? 0x8b9099 : 0x606570))
        #expect(p.line == (dark ? 0x2a2f3a : 0xd5d9e0))
        #expect(p.card == p.background)
        #expect(p.color(.ended) == p.dim)
    }
}

@Test @MainActor func terminalHeaderAgeAndWatcherNoticeKeepErrorsVisible() {
    let model = MenubarModel()
    #expect(model.checkedAge(now: .distantPast) == "not checked yet")
    #expect(model.watcherNotice == "Starting watcher…")
    model.receive(.line(.tick("2026-11-10T22:20:00.000Z")))
    model.receive(.status(.watching))
    let now = ISO8601DateFormatter().date(from: "2026-11-10T22:20:02Z")!
    #expect(model.checkedAge(now: now) == "2s ago")
    #expect(model.watcherNotice == nil)
    model.receive(.status(.stopped("gone", retryIn: 2)))
    model.actionNotice = "copied id"
    #expect(model.watcherNotice == "Watcher stopped: gone · retrying in 2s · copied id")
}

@Test func terminalKeepsEndedParentBetweenItsNeighborsWhileAnyChildIsNotEnded() throws {
    for status in ["needs_you", "stuck", "working", "your_turn", "idle", "unknown", nil] {
        var child = terminalRow("child", status: status ?? "unknown", tool: "codex")
        if status == nil { child.removeValue(forKey: "status") }
        let block = RepoBlock(try terminalRepo([
            terminalRow("before", status: "working"),
            terminalRow("ended", status: "ended", children: [
                terminalRow("finished", status: "ended", tool: "codex"), child,
            ]),
            terminalRow("after", status: "idle"),
        ]))
        #expect(block.items.compactMap(\.session).map(\.id) == ["before", "ended", "child", "after"])
        #expect(block.items.map(\.text) == ["Full title before", "Full title ended", "",
            "1 codex run finished, last 1:32am", "Full title after"])
        #expect(block.items[1].action == .open("Open in app"))
        #expect(block.counts.map(\.text) == ["7 working"])
    }
}

@Test func terminalFoldsEndedFamiliesAsSessionsWithoutOrphanRunSummaries() throws {
    let block = RepoBlock(try terminalRepo([
        terminalRow("ended", status: "ended", children: [
            terminalRow("first-run", status: "ended", tool: "codex"),
            terminalRow("second-run", status: "ended", tool: "codex"),
        ]),
        terminalRow("other", status: "ended", tool: "codex"),
    ]))
    #expect(block.items.map(\.text) == ["2 other sessions ended"])
    #expect(block.items.compactMap(\.session).isEmpty)
    #expect(block.items.allSatisfy { $0.action == nil })
    #expect(block.counts.map(\.text) == ["7 working"])
    let lone = RepoBlock(try terminalRepo([terminalRow("ended", status: "ended")]))
    #expect(lone.items.map(\.text) == ["1 other session ended"])
}

@Test func terminalFinishedSummaryRetainsHeuristicAndLikelyMatches() throws {
    for match in ["heuristic", "likely"] {
        var child = terminalRow("child", status: "ended", tool: "codex")
        child["match"] = match
        let block = RepoBlock(try terminalRepo([terminalRow("parent", status: "idle", children: [child])]))
        #expect(block.items.last?.text == "1 codex run finished (1 likely), last 1:32am")
        #expect(block.items.last?.action == nil)
    }
    var heuristic = terminalRow("heuristic", status: "ended", tool: "codex"); heuristic["match"] = "heuristic"
    var likely = terminalRow("likely", status: "ended", tool: "codex"); likely["match"] = "likely"
    var live = terminalRow("live", status: "working", tool: "codex"); live["match"] = "likely"
    let exact = terminalRow("exact", status: "ended", tool: "codex")
    let mixed = RepoBlock(try terminalRepo([terminalRow("parent", status: "working", children: [heuristic, likely, exact, live])]))
    #expect(mixed.items.last?.text == "3 codex runs finished (2 likely)")
    #expect(mixed.items.compactMap(\.session).map(\.id) == ["parent", "live"])
}
