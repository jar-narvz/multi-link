import Foundation
import SwiftUI

public enum BoardTint: Sendable { case foreground, dim, claude, codex, ok, warn, stale, working, yourTurn, needsYou, stuck, idle, ended }

public struct BoardPalette: Sendable {
    private let dark: Bool
    public let foreground: UInt32
    public let background: UInt32
    public let card: UInt32
    public let line: UInt32
    public let dim: UInt32
    public let detail: UInt32
    public let selection: UInt32
    public let claude: UInt32
    public let codex: UInt32
    public let ok: UInt32
    public let warn: UInt32
    public let stale: UInt32

    public init(dark: Bool) {
        self.dark = dark
        foreground = dark ? 0xd7dae0 : 0x242428
        // Terminal variant B uses one surface for the window and its square boxes.
        background = dark ? 0x0e1014 : 0xfbfbfa
        card = background
        line = dark ? 0x2a2f3a : 0xd5d9e0
        dim = dark ? 0x8b9099 : 0x606570
        detail = dim
        selection = dark ? 0x28282b : 0xededf0
        claude = dark ? 0xd3a283 : 0x925737
        codex = dark ? 0x8fabcf : 0x47658b
        ok = dark ? 0x76b08a : 0x467451
        warn = dark ? 0xd4bb6a : 0x79621f
        stale = dark ? 0xd17f7a : 0x994d49
    }

    public func color(_ tint: BoardTint) -> UInt32 {
        switch tint {
        case .foreground: foreground
        case .dim: dim
        case .claude: claude
        case .codex: codex
        case .ok, .yourTurn: ok
        case .warn, .needsYou: warn
        case .stale, .stuck: stale
        case .working: dark ? 0xcb7f45 : 0x945523
        case .idle: dark ? 0x8b9099 : 0x626771
        case .ended: dim
        }
    }

    public func phraseColor(_ row: RowPresentation) -> UInt32 {
        row.status == nil ? dim : color(row.tint)
    }

    public func toolColor(_ row: RowPresentation) -> UInt32? {
        switch row.toolName {
        case "claude": claude
        case "codex": codex
        default: nil
        }
    }

    public func blockStyle(_ block: RepoBlock) -> BlockStyle {
        let outline: UInt32
        switch block.status {
        case "working": outline = color(.working)
        case "your_turn": outline = color(.yourTurn)
        case "needs_you": outline = color(.needsYou)
        case "stuck": outline = color(.stuck)
        case "idle": outline = dark ? 0x5b616b : 0x9398a1
        case "ended": outline = dim
        default: outline = line
        }
        return BlockStyle(outline: outline, fill: card, dashed: block.status == "idle")
    }
}

public struct BlockStyle: Sendable {
    public let outline: UInt32?
    public let fill: UInt32?
    public let dashed: Bool
}

/// Wire counts already include children; never recount the flattened display rows.
public struct StatusCount: Identifiable, Sendable {
    public let id: String
    public let text: String
    public let symbol: String
    public let tint: BoardTint
    public var summary: String { "\(symbol) \(text)" }

    public static func items(_ counts: [String: Int]?) -> [StatusCount] {
        let roles: [(String, String, String, BoardTint)] = [
            ("needs_you", "needs you", "◆", .needsYou), ("working", "working", "●", .working),
            ("your_turn", "done", "✓", .yourTurn), ("idle", "idle", "◌", .idle),
            ("stuck", "stuck", "!", .stuck),
        ]
        return roles.compactMap { key, name, symbol, tint in
            guard let count = counts?[key], count > 0 else { return nil }
            return StatusCount(id: key, text: "\(count) \(name)", symbol: symbol, tint: tint)
        }
    }
}

public enum PopoverSizing {
    public static let width: CGFloat = 432

    /// visibleFrame excludes the menu bar/Dock. Reserve another 24 pt for the host's window edges.
    public static func listHeight(content: CGFloat, screen: CGFloat, header: CGFloat, footer: CGFloat) -> CGFloat {
        min(max(0, content), max(0, screen - header - footer - 24))
    }
}

public enum RowAction: Equatable, Sendable {
    case open(String), copy
    public var title: String {
        switch self { case .open(let title): title; case .copy: "Copy id" }
    }
}

public struct RowPresentation: Identifiable, Sendable {
    public let id: String
    public let label: String
    public let phrase: String
    public let symbol: String
    public let tint: BoardTint
    public let isChild: Bool
    public let depth: Int
    public let ancestry: String?
    public var nested: Bool { depth > 0 }
    public var accessibilityText: String {
        [label, isChild ? title : nil, phrase, detail, ancestry, action.title].compactMap { $0 }.joined(separator: ", ")
    }
    public let action: RowAction
    public let opens: String?
    public let status: String?
    public let needs: String?
    public let detail: String?
    public let labelPrefix: String
    public let toolName: String?
    public var title: String {
        if isChild && [" · exact", " · likely", " · heuristic"].contains(labelSuffix) {
            return labelSuffix == " · likely" ? "likely · time match" : ""
        }
        return String(labelSuffix.dropFirst(labelSuffix.hasPrefix(" · ") ? 3 : 0))
    }
    /// A guess always says so: only `titleText` may be cut.
    public var titleSuffix: String {
        isChild && title.hasSuffix(" · likely") ? " · likely" : ""
    }
    public var titleText: String { String(title.dropLast(titleSuffix.count)) }
    public var toolColumn: String { (isChild ? "└ " : "") + (toolName ?? "") }
    public let labelSuffix: String

    public init(id: String, label: String, phrase: String, state: String, harness: String,
                opens: String?, isChild: Bool = false, status: String? = nil, needs: String? = nil, detail: String? = nil,
                depth: Int = 0, ancestry: String? = nil) {
        self.depth = max(0, depth)
        self.ancestry = ancestry
        self.id = id
        self.label = label
        self.phrase = phrase
        self.status = status
        self.needs = needs
        self.detail = detail
        if let status {
            switch status {
            case "working": self.symbol = "●"; self.tint = .working
            case "your_turn": self.symbol = "✓"; self.tint = .yourTurn
            case "needs_you": self.symbol = "◆"; self.tint = .needsYou
            case "stuck": self.symbol = "!"; self.tint = .stuck
            case "idle": self.symbol = "◌"; self.tint = .idle
            case "ended": self.symbol = "○"; self.tint = .ended
            default: self.symbol = "?"; self.tint = .ended
            }
        } else {
            self.symbol = Self.symbol(state: state)
            self.tint = Self.tint(state: state, harness: harness)
        }
        let prefix = isChild ? "└ " : ""
        if ["claude", "codex"].contains(harness), label.hasPrefix(prefix + harness) {
            self.labelPrefix = prefix
            self.toolName = harness
            self.labelSuffix = String(label.dropFirst(prefix.count + harness.count))
        } else {
            self.labelPrefix = ""
            self.toolName = nil
            self.labelSuffix = label
        }
        self.isChild = isChild
        self.action = Self.action(opens: opens)
        self.opens = opens
    }

    public static func symbol(state: String) -> String {
        switch state {
        case "busy": "●"
        case "waiting", "stale": "◆"
        case "idle": "○"
        case "finished": "✓"
        default: "·"
        }
    }

    public static func tint(state: String, harness: String) -> BoardTint {
        switch state {
        case "busy": harness == "claude" ? .claude : .codex
        case "waiting": .warn
        case "stale": .stale
        case "finished": .ok
        default: .dim
        }
    }

    public static func action(opens: String?) -> RowAction {
        switch opens {
        case "app": .open("Open in app")
        case "terminal": .open("Jump to terminal")
        default: .copy
        }
    }

    public static func isLikelyMatch(_ match: String) -> Bool {
        match == "heuristic" || match == "likely"
    }

    public static func childLabel(harness: String, match: String) -> String {
        "└ \(harness) · \(isLikelyMatch(match) ? "likely" : match)"
    }
}

public struct RepoBlock: Identifiable, Sendable {
    public let id: String
    public let header: String
    public let rows: [RowPresentation]
    public let status: String?
    public let step: String?
    public let counts: [StatusCount]
    public let items: [RepoItem]
    /// Empty counts must not erase a strip of the box's top border.
    public var countsInset: CGFloat { counts.isEmpty ? 0 : 6 }

    /// `now` is the report clock, so an age agrees with the phrases Rust wrote.
    public init(_ repo: Repository, now: String? = nil) {
        // Rust owns box status. Retain the pre-29.10 ranking only for older wire payloads.
        let priority = ["needs_you", "stuck", "your_turn", "working", "unknown", "ended"]
        status = repo.status ?? repo.rows.compactMap(\.status).min {
            (priority.firstIndex(of: $0) ?? 4) < (priority.firstIndex(of: $1) ?? 4)
        }
        id = repo.repo
        header = repo.name
        counts = StatusCount.items(repo.statuses)
        step = repo.step.map {
            "step \($0.id)" + ($0.title.map { " " + $0 } ?? "") + ($0.more > 0 ? " +\($0.more)" : "")
        }
        items = Self.displayItems(repo, now: now)
        rows = repo.rows.flatMap { row in
            [Self.presentation(row, in: repo)] + row.children.map { Self.presentation($0, parent: row) }
        }
    }

    private static func presentation(_ row: Row, in repo: Repository) -> RowPresentation {
        let parent = repo.rows.first { $0.id == row.started_by }
        return RowPresentation(id: row.id, label: row.harness + " · " + row.label,
            phrase: row.phrase, state: row.state, harness: row.harness, opens: row.opens,
            status: row.status, needs: row.needs, detail: row.detail, depth: row.depth ?? 0,
            ancestry: parent.map { "started by " + $0.label })
    }

    private static func presentation(_ child: Child, parent: Row) -> RowPresentation {
        RowPresentation(id: child.id, label: child.label.map {
            "└ " + child.harness + " · " + $0 + (RowPresentation.isLikelyMatch(child.match) ? " · likely" : "")
        } ?? RowPresentation.childLabel(harness: child.harness, match: child.match),
            phrase: child.phrase, state: child.state, harness: child.harness, opens: child.opens,
            isChild: true, status: child.status, needs: child.needs, detail: child.detail,
            depth: (parent.depth ?? 0) + 1)
    }

    private static func displayItems(_ repo: Repository, now: String?) -> [RepoItem] {
        var result: [RepoItem] = []
        var ended = 0
        var idle = 0
        // Filter the Rust preorder without rebuilding or sorting a tree. A shown
        // row keeps the preceding ancestors described by its wire depth.
        var shown = Set<String>()
        var ancestors: [String] = []
        for row in repo.rows {
            let depth = max(0, row.depth ?? 0)
            ancestors = Array(ancestors.prefix(depth))
            if row.folded != true && (row.status != "ended" || row.children.contains(where: { $0.status != "ended" })) {
                shown.insert(row.id)
                shown.formUnion(ancestors)
            }
            ancestors.append(row.id)
        }
        for row in repo.rows {
            if row.folded == true {
                idle += 1
                continue
            }
            if !shown.contains(row.id) {
                // Count the parent session once, including all of its ended runs.
                ended += 1
                continue
            }
            let session = presentation(row, in: repo)
            result.append(RepoItem(id: row.id, text: session.title, session: session))
            if let running = row.subagents_running {
                result.append(RepoItem(id: row.id + ":subagents",
                    text: "\(running.count) subagent\(running.count == 1 ? "" : "s")", session: nil,
                    depth: max(0, row.depth ?? 0) + 1, phrase: workingPhrase(since: running.since, now: now),
                    owner: row.label))
            }
            var finished: [Child] = []
            for child in row.children {
                if child.status == "ended", child.harness == "codex" { finished.append(child) }
                else if child.status == "ended" { ended += 1 }
                else {
                    let session = presentation(child, parent: row)
                    result.append(RepoItem(id: child.id, text: session.title, session: session))
                }
            }
            if !finished.isEmpty {
                result.append(RepoItem(id: row.id + ":finished", text: finishedSummary(finished), session: nil, depth: row.depth ?? 0))
            }
        }
        if ended > 0 {
            result.append(RepoItem(id: repo.repo + ":ended", text:
                "\(ended) \(result.isEmpty ? "" : "other ")session\(ended == 1 ? "" : "s") ended", session: nil))
        }
        if idle > 0 {
            result.append(RepoItem(id: repo.repo + ":idle", text: "\(idle) more idle", session: nil))
        }
        return result
    }


    private static func workingPhrase(since: String, now: String?) -> String {
        let formatter = ISO8601DateFormatter()
        formatter.formatOptions = [.withInternetDateTime, .withFractionalSeconds]
        guard let start = formatter.date(from: since), let end = now.flatMap(formatter.date(from:)) else {
            return "working"
        }
        // Whole milliseconds, as Rust counts: a Double falls just short of an exact minute.
        let minutes = max(1, Int((end.timeIntervalSince(start) * 1000).rounded()) / 60_000)
        return minutes >= 60 ? "working · \(minutes / 60) h" : "working · \(minutes) min"
    }

    private static func finishedSummary(_ finished: [Child]) -> String {
        // Only choose a latest run when the wire proves which one it is.
        let latest = finished.count == 1 ? finished.first :
            (finished.allSatisfy { $0.status_since != nil }
                ? finished.max { $0.status_since! < $1.status_since! } : nil)
        let phrase = latest?.phrase ?? ""
        let clock = phrase.range(of: #"^done ([1-9]|1[0-2]):[0-5][0-9](am|pm)$"#, options: .regularExpression)
        let suffix = clock == nil ? "" : ", last " + phrase.dropFirst(5)
        let likely = finished.filter { RowPresentation.isLikelyMatch($0.match) }.count
        let uncertainty = likely > 0 ? " (\(likely) likely)" : ""
        return "\(finished.count) codex run\(finished.count == 1 ? "" : "s") finished" + uncertainty + suffix
    }

}

extension MenubarModel {
    public var iconText: String {
        if let report {
            let needsYou = report.statuses?["needs_you"] ?? report.waiting
            if needsYou > 0 { return "ml ◆\(needsYou)" }
        }
        // `running` only knows sessions busy themselves, not one kept working by subagents.
        let working = report?.running == true || (report?.statuses?["working"] ?? 0) > 0
        return working ? "ml" : "ml ○"
    }

    // The CLI is the ordering authority (tier, activity, path); preserve its array verbatim.
    public var blocks: [RepoBlock] { report.map { report in report.repos.map { RepoBlock($0, now: report.now) } } ?? [] }

    public func checkedAge(now: Date) -> String {
        let formatter = ISO8601DateFormatter()
        formatter.formatOptions = [.withInternetDateTime, .withFractionalSeconds]
        let date = checkedAt.flatMap { formatter.date(from: $0) }
        return date.map { "\(max(0, Int(now.timeIntervalSince($0))))s ago" } ?? "not checked yet"
    }

    public func footer(now: Date) -> String {
        let age = checkedAge(now: now)
        let checked = age == "not checked yet" ? age : "checked " + age
        return [checked, watcherNotice].compactMap { $0 }.joined(separator: " · ")
    }

    public var watcherNotice: String? {
        let message: String?
        switch status {
        case .idle: message = "Starting watcher…"
        case .watching, .quit: message = nil
        case .tooOld: message = "multi-link too old · rebuild the CLI"
        case .notFound(let paths): message = "multi-link not found · tried " + paths.joined(separator: ", ")
        case .failed(let error): message = error
        case .stopped(let error, let delay): message = "Watcher stopped: \(error) · retrying in \(Int(delay))s"
        }
        let parts = [message, actionNotice].compactMap { $0 }
        return parts.isEmpty ? nil : parts.joined(separator: " · ")
    }
}

/// Repo names retain their normal case; step metadata is displayed separately.
public struct RepositoryHeader: View {
    private let text: String
    public init(_ text: String) { self.text = text }
    public var body: some View {
        Text(text)
            .font(.system(size: 12, weight: .semibold, design: .monospaced))
            .lineLimit(1)
            .truncationMode(.tail)
            .frame(maxWidth: .infinity, minHeight: 19, alignment: .leading)
    }
}

/// A fold has no session, so it cannot acquire the hidden session's action.
public struct RepoItem: Identifiable, Sendable {
    public let id: String
    public let text: String
    public let session: RowPresentation?
    public var depth: Int = 0
    /// Set only on a running-subagents row, with the title of the session above it.
    public var phrase: String? = nil
    public var owner: String? = nil
    public var action: RowAction? { session?.action }
    public var accessibilityText: String {
        [text, phrase, owner.map { "started by " + $0 }].compactMap { $0 }.joined(separator: ", ")
    }
}

public enum TerminalColumns {
    public struct RowWidths {
        public let glyph: CGFloat, tool: CGFloat, title: CGFloat, phrase: CGFloat
        public let titleInset: CGFloat
        public let indent: CGFloat, branch: CGFloat
    }
    public struct HeaderWidths {
        public let name: CGFloat, step: CGFloat
        public let countsBelow: Bool
    }
    public static func row(width: CGFloat, phrase: CGFloat, child: Bool = false, depth: Int = 0) -> RowWidths {
        let nested = depth > 0
        let indent = nested ? CGFloat(min(3, max(0, depth))) * 14 : 0
        let branch: CGFloat = nested ? 14 : 0
        return RowWidths(glyph: 16, tool: 56,
            title: max(0, width - indent - branch - 16 - 56 - phrase - 8), phrase: phrase,
            titleInset: child && !nested ? 8 : 0, indent: indent, branch: branch)
    }
    public static func header(width: CGFloat, name: CGFloat, step: CGFloat, counts: CGFloat) -> HeaderWidths {
        let below = counts > max(0, width - min(name, 72) - 8)
        let available = max(0, width - (below || counts == 0 ? 0 : counts + 8))
        let fittedName = min(name, available)
        let fittedStep = min(step, max(0, available - fittedName - 8))
        return HeaderWidths(name: fittedName, step: fittedStep, countsBelow: below)
    }
}
