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
    #expect(block.items.map(\.text) == ["Full title parent", "Full title live", "1 codex run finished, last 1:32am",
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
    #expect(block.items.compactMap(\.session).map(\.title) == ["Full title p", "Full title kid · likely"])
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
        #expect(block.items.map(\.text) == ["Full title before", "Full title ended", "Full title child",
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
    #expect(block.items.map(\.text) == ["2 sessions ended"])
    #expect(block.items.compactMap(\.session).isEmpty)
    #expect(block.items.allSatisfy { $0.action == nil })
    #expect(block.counts.map(\.text) == ["7 working"])
    let lone = RepoBlock(try terminalRepo([terminalRow("ended", status: "ended")]))
    #expect(lone.items.map(\.text) == ["1 session ended"])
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

@Test func startedFamilyUsesWireDepthAndKeepsEndedAncestor() throws {
    var child = terminalRow("child", status: "ended"); child["started_by"] = "parent"; child["depth"] = 1
    var grandchild = terminalRow("grandchild", status: "working", children: [terminalRow("run", status: "working", tool: "codex")])
    grandchild["started_by"] = "child"; grandchild["depth"] = 2
    var folded = terminalRow("folded", status: "ended"); folded["depth"] = 2; folded["started_by"] = "child"
    let block = RepoBlock(try terminalRepo([terminalRow("parent", status: "ended"), child, grandchild, folded]))
    #expect(block.items.compactMap(\.session).map(\.id) == ["parent", "child", "grandchild", "run"])
    #expect(block.items.compactMap(\.session).map(\.depth) == [0, 1, 2, 3])
    #expect(block.items.compactMap(\.session)[1].ancestry == "started by Full title parent")
    #expect(block.items.last?.text == "1 other session ended")
}

@Test func startedFamilyFoldsStayLocalAndAccessibilityKeepsOwnWords() throws {
    var child = terminalRow("child", status: "ended"); child["depth"] = 1; child["started_by"] = "parent"
    var grandchild = terminalRow("grandchild", status: "needs_you", children: [terminalRow("old-run", status: "ended", tool: "codex")])
    grandchild["depth"] = 2; grandchild["started_by"] = "child"
    grandchild["detail"] = "Approve this command"; grandchild["phrase"] = "needs you · 1 min"
    let repo = try terminalRepo([terminalRow("before", status: "idle"), terminalRow("parent", status: "ended"),
        child, grandchild, terminalRow("after", status: "ended")])
    #expect(repo.rows[0].depth == nil); #expect(repo.rows[0].started_by == nil)
    #expect(repo.rows[2].depth == 1); #expect(repo.rows[2].started_by == "parent")
    let block = RepoBlock(repo)
    #expect(block.items.compactMap(\.session).map(\.id) == ["before", "parent", "child", "grandchild"])
    #expect(block.items.map(\.depth) == [0, 0, 0, 0, 2, 0])
    #expect(block.items[4].text == "1 codex run finished, last 1:32am")
    #expect(block.items[4].action == nil)
    #expect(block.items.last?.text == "1 other session ended")
    let row = block.items[3].session!
    #expect(row.accessibilityText == "claude · Full title grandchild, needs you · 1 min, Approve this command, started by Full title child, Open in app")
    #expect(row.symbol == "◆"); #expect(row.title == "Full title grandchild")
}

@Test func startedFamilyAtAnyDepthKeepsAncestorAndCapsOnlyIndentation() throws {
    for status in ["working", "idle", "your_turn", "unknown", nil] {
        var rows = [terminalRow("root", status: "ended")]
        for depth in 1...5 {
            var row = terminalRow("d\(depth)", status: "ended")
            row["depth"] = depth; row["started_by"] = depth == 1 ? "root" : "d\(depth - 1)"
            if depth == 5 {
                var run = terminalRow("run", status: status ?? "unknown", tool: "codex")
                if status == nil { run.removeValue(forKey: "status") }
                row["children"] = [run]
            }
            rows.append(row)
        }
        let block = RepoBlock(try terminalRepo(rows))
        #expect(block.items.compactMap(\.session).map(\.id) == ["root", "d1", "d2", "d3", "d4", "d5", "run"])
        #expect(block.rows.last?.depth == 6)
    }
    for depth in [1, 2, 3, 4, 12] {
        let widths = TerminalColumns.row(width: 386, phrase: 108, depth: depth)
        #expect(widths.indent == CGFloat(min(3, depth)) * 14)
        #expect(widths.branch == 14); #expect(widths.phrase == 108)
        #expect(widths.title + widths.indent + widths.branch + widths.glyph + widths.tool + widths.phrase + 8 == 386)
        #expect(TerminalColumns.row(width: 100, phrase: 108, depth: depth).phrase == 108)
    }
}

@Test func codexRunUsesItsWireLabelOwnGlyphAndOneLevelIndent() throws {
    var run = terminalRow("run", status: "your_turn", tool: "codex")
    run["label"] = "step 29.11c"; run["match"] = "likely"; run["phrase"] = "done · 2 min"
    let block = RepoBlock(try terminalRepo([terminalRow("parent", status: "your_turn", children: [run])]))
    let child = try #require(block.items.last?.session)
    #expect(child.title == "step 29.11c · likely")
    #expect(child.titleText == "step 29.11c" && child.titleSuffix == " · likely")
    #expect(child.symbol == "✓")
    #expect(child.depth == 1)
    #expect(child.nested)
    let widths = TerminalColumns.row(width: 386, phrase: 108, child: true, depth: 1)
    #expect(widths.indent == 14)
    #expect(widths.branch == 14)
}

@Test func terminalConsumesRustIdleFoldWithoutPickingAndKeepsCounts() throws {
    for count in [0, 3, 4, 8] {
        let rows = (0..<count).map { i -> [String: Any] in
            var row = terminalRow("idle-\(i)", status: "idle")
            if i >= 3 { row["folded"] = true }
            return row
        }
        let block = RepoBlock(try terminalRepo(rows))
        #expect(block.items.compactMap(\.session).map(\.id) == (0..<min(3, count)).map { "idle-\($0)" })
        #expect(block.rows.count == count)
        if count > 3 {
            #expect(block.items.last?.text == "\(count - 3) more idle")
            #expect(block.items.last?.session == nil)
            #expect(block.items.last?.action == nil)
            #expect(block.items.count == 4)
        }
    }
    // Older reports, and any Rust pick, are accepted without a local cap.
    let block = RepoBlock(try terminalRepo((0..<8).map { terminalRow("idle-\($0)", status: "idle") }))
    #expect(block.items.compactMap(\.session).count == 8)
}

@Test func runningSubagentsAreOneActionlessRowUnderTheirSessionAtEveryDepth() throws {
    let since = "2026-12-30T10:00:30.000Z"
    let run = { (id: String, status: String) in terminalRow(id, status: status, tool: "codex") }
    var parent = terminalRow("p", status: "working", children: [run("p-run", "working"), run("old", "ended")])
    parent["subagents_running"] = ["count": 4, "since": since]
    var child = terminalRow("c", status: "needs_you", children: [run("c-run", "working")])
    child["depth"] = 1; child["started_by"] = "p"
    child["subagents_running"] = ["count": 1, "since": "2026-12-30T08:07:59.000Z"]
    var deep = terminalRow("deep", status: "working")
    deep["depth"] = 5; deep["started_by"] = "c"
    deep["subagents_running"] = ["count": 2, "since": "2026-12-30T10:09:00.000Z"]
    let block = RepoBlock(try terminalRepo([parent, child, deep, terminalRow("plain", status: "your_turn")]),
                          now: "2026-12-30T10:07:59.000Z")
    #expect(block.items.map(\.text) == ["Full title p", "4 subagents", "Full title p-run",
        "1 codex run finished, last 1:32am", "Full title c", "1 subagent", "Full title c-run",
        "Full title deep", "2 subagents", "Full title plain"])
    let agents = block.items.filter { $0.phrase != nil }
    // The clock rule of every other phrase: at least one minute, whole hours from 60.
    #expect(agents.map(\.phrase) == ["working · 7 min", "working · 2 h", "working · 1 min"])
    #expect(agents.map(\.depth) == [1, 2, 6])
    #expect(agents.allSatisfy { $0.session == nil && $0.action == nil })
    #expect(agents[0].accessibilityText == "4 subagents, working · 7 min, started by Full title p")
    #expect(Set(block.items.map(\.id)).count == block.items.count)
    // Wire counts and backing rows know nothing about the extra lines.
    #expect(block.counts.map(\.text) == ["7 working"])
    #expect(block.rows.map(\.id) == ["p", "p-run", "old", "c", "c-run", "deep", "plain"])
    // An older report has no field; without a clock the age is left out, not guessed.
    #expect(RepoBlock(try terminalRepo([terminalRow("p", status: "working")])).items.count == 1)
    #expect(RepoBlock(try terminalRepo([deep])).items.last?.phrase == "working")
}

@Test @MainActor func subagentAgeUsesTheReportClockAndTheIconShowsWork() throws {
    var row = terminalRow("p", status: "working"); row["state"] = "idle"
    row["subagents_running"] = ["count": 1, "since": "2026-12-30T10:00:00.000Z"]
    let line = try JSONSerialization.data(withJSONObject: [
        "v": 1, "now": "2026-12-30T10:03:00.000Z", "waiting": 0, "running": false,
        "statuses": ["working": 1], "repos": [[
            "repo": "/repo", "name": "repo", "tier": "other", "last_activity": "now",
            "status": "working", "statuses": ["working": 1], "rows": [row]]],
    ])
    let model = MenubarModel()
    model.receive(.line(try WireMessage.decode(line)))
    #expect(model.blocks[0].items.last?.phrase == "working · 3 min")
    // `running` is the legacy busy flag; a session kept working by subagents is not idle.
    #expect(model.iconText == "ml")
}

@Test func h8EndedSummaryHasOtherOnlyWhenSomethingElseIsDrawn() throws {
    let lone = RepoBlock(try terminalRepo([terminalRow("ended", status: "ended")]))
    #expect(lone.items.map(\.text) == ["1 session ended"])
    let several = RepoBlock(try terminalRepo([terminalRow("a", status: "ended"), terminalRow("b", status: "ended")]))
    #expect(several.items.map(\.text) == ["2 sessions ended"])
    let mixed = RepoBlock(try terminalRepo([terminalRow("work", status: "working"), terminalRow("ended", status: "ended")]))
    #expect(mixed.items.last?.text == "1 other session ended")
}

@Test func h8EmptyCountsLeaveNoHeaderCutout() throws {
    let json = #"{"repo":"/synthetic","name":"synthetic","tier":"recent","last_activity":"now","statuses":{},"rows":[]}"#
    let empty = try JSONDecoder().decode(Repository.self, from: Data(json.utf8))
    #expect(RepoBlock(empty).countsInset == 0)
    let counted = RepoBlock(try terminalRepo([terminalRow("working", status: "working")]))
    #expect(counted.countsInset == 6)
}
