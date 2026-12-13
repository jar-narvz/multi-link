import Foundation
import SwiftUI

public enum BoardTint: Sendable { case foreground, dim, claude, codex, ok, warn, stale, working, yourTurn, needsYou, stuck, ended }

public struct BoardPalette: Sendable {
    private let dark: Bool
    public let foreground: UInt32
    public let background: UInt32
    public let line: UInt32
    public let dim: UInt32
    public let selection: UInt32
    public let claude: UInt32
    public let codex: UInt32
    public let ok: UInt32
    public let warn: UInt32
    public let stale: UInt32

    public init(dark: Bool) {
        self.dark = dark
        foreground = dark ? 0xece8e1 : 0x1d1c1a
        background = dark ? 0x201f1d : 0xfbfaf8
        line = dark ? 0x34312d : 0xe2ded8
        dim = dark ? 0x958f85 : 0x7a756d
        selection = dark ? 0x2c2a27 : 0xece8e2
        claude = dark ? 0xdf9b79 : 0xc2714a
        codex = dark ? 0x8cb9f1 : 0x3f7fd0
        ok = dark ? 0x7fbf8e : 0x3f8f55
        warn = dark ? 0xd6a243 : 0xb07a12
        stale = dark ? 0xe08a7c : 0xa3463a
    }

    public func color(_ tint: BoardTint) -> UInt32 {
        switch tint {
        case .foreground: foreground
        case .dim: dim
        case .claude: claude
        case .codex: codex
        case .ok: ok
        case .warn: warn
        case .stale: stale
        case .working: dark ? 0x0a84ff : 0x1659d6
        case .yourTurn: dark ? 0x30d158 : 0x1b7d3e
        case .needsYou: dark ? 0xffd60a : 0x8c6400
        case .stuck: dark ? 0xff453a : 0xc03d3d
        case .ended: dark ? 0x8a919c : 0x6b7380
        }
    }

    public func phraseColor(_ row: RowPresentation) -> UInt32 {
        row.status == nil ? dim : color(row.tint)
    }

    public func toolColor(_ row: RowPresentation) -> UInt32? {
        switch row.toolName {
        case "claude": dark ? 0xf2a36b : 0xb4582a
        case "codex": dark ? 0x7db3ff : 0x2c64c4
        default: nil
        }
    }

    public func blockStyle(_ block: RepoBlock) -> BlockStyle {
        let outline: UInt32?
        switch block.status {
        case "working": outline = dark ? 0x0a84ff : 0x007aff
        case "your_turn": outline = dark ? 0x30d158 : 0x28a745
        case "needs_you": outline = dark ? 0xffd60a : 0xe0a800
        case "stuck": outline = dark ? 0xff453a : 0xff3b30
        default: outline = nil
        }
        return BlockStyle(outline: outline, fill: nil)
    }
}

/// State adds an outline only; the existing neutral background stays underneath.
public struct BlockStyle: Sendable {
    public let outline: UInt32?
    public let fill: UInt32?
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
    public let action: RowAction
    public let opens: String?
    public let status: String?
    public let needs: String?
    public let labelPrefix: String
    public let toolName: String?
    public let labelSuffix: String

    public init(id: String, label: String, phrase: String, state: String, harness: String,
                opens: String?, isChild: Bool = false, status: String? = nil, needs: String? = nil) {
        self.id = id
        self.label = label
        self.phrase = phrase
        self.status = status
        self.needs = needs
        if let status {
            switch status {
            case "working": self.symbol = "●"; self.tint = .working
            case "your_turn": self.symbol = "◇"; self.tint = .yourTurn
            case "needs_you": self.symbol = "◆"; self.tint = .needsYou
            case "stuck": self.symbol = "!"; self.tint = .stuck
            case "ended": self.symbol = "○"; self.tint = .ended
            default: self.symbol = "?"; self.tint = .ended
            }
        } else {
            self.symbol = Self.symbol(state: state)
            self.tint = Self.tint(state: state, harness: harness)
        }
        let prefix = isChild ? "└ " : ""
        if status != nil, ["claude", "codex"].contains(harness), label.hasPrefix(prefix + harness) {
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

    public static func childLabel(harness: String, match: String) -> String {
        "└ \(harness) · \(match == "heuristic" ? "likely" : match)"
    }
}

public struct RepoBlock: Identifiable, Sendable {
    public let id: String
    public let header: String
    public let rows: [RowPresentation]
    public let status: String?

    public init(_ repo: Repository) {
        // Match the board's top-level row priority; never infer status from a legacy state.
        let priority = ["needs_you", "stuck", "your_turn", "working", "unknown", "ended"]
        status = repo.rows.compactMap(\.status).min {
            (priority.firstIndex(of: $0) ?? 4) < (priority.firstIndex(of: $1) ?? 4)
        }
        id = repo.repo
        header = repo.name + (repo.step.map {
            " · step \($0.id)" + ($0.title.map { " " + $0 } ?? "") + ($0.more > 0 ? " +\($0.more)" : "")
        } ?? "")
        rows = repo.rows.flatMap { row in
            [RowPresentation(id: row.id, label: row.harness + " · " + row.label, phrase: row.phrase, state: row.state,
                             harness: row.harness, opens: row.opens, status: row.status, needs: row.needs)] + row.children.map { child in
                RowPresentation(id: child.id, label: RowPresentation.childLabel(harness: child.harness, match: child.match),
                                phrase: child.phrase, state: child.state, harness: child.harness,
                                opens: child.opens, isChild: true, status: child.status, needs: child.needs)
            }
        }
    }
}

extension MenubarModel {
    public var iconText: String {
        if let report, report.waiting > 0 { return "ml \(report.waiting)" }
        return report?.running == true ? "ml" : "ml ○"
    }

    // The CLI is the ordering authority (tier, activity, path); preserve its array verbatim.
    public var blocks: [RepoBlock] { report?.repos.map(RepoBlock.init) ?? [] }

    public func footer(now: Date) -> String {
        let formatter = ISO8601DateFormatter()
        formatter.formatOptions = [.withInternetDateTime, .withFractionalSeconds]
        let date = checkedAt.flatMap { formatter.date(from: $0) }
        let checked = date.map { "checked \(max(0, Int(now.timeIntervalSince($0))))s ago" } ?? "not checked yet"
        let message: String?
        switch status {
        case .idle: message = "Starting watcher…"
        case .watching, .quit: message = nil
        case .tooOld: message = "multi-link too old · rebuild the CLI"
        case .notFound(let paths): message = "multi-link not found · tried " + paths.joined(separator: ", ")
        case .failed(let error): message = error
        case .stopped(let error, let delay): message = "Watcher stopped: \(error) · retrying in \(Int(delay))s"
        }
        return [checked, message, actionNotice].compactMap { $0 }.joined(separator: " · ")
    }
}

/// Shared header layout so long step titles use the same single-line policy in every block.
public struct RepositoryHeader: View {
    private let text: String
    public init(_ text: String) { self.text = text }
    public var body: some View {
        Text(text.uppercased())
            .font(.system(size: 10, weight: .semibold))
            .tracking(0.7)
            .lineLimit(1)
            .truncationMode(.tail)
            .frame(maxWidth: .infinity, alignment: .leading)
    }
}
