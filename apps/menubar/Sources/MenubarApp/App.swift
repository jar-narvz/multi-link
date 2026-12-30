import AppKit
import MenubarCore
import SwiftUI
import UserNotifications

@main
@MainActor enum EntryPoint {
    static func main() {
        let args = CommandLine.arguments
        if args.count > 1, args[1] == "--render-setup" {
            guard args.count == 3 else { fputs("usage: --render-setup <dir>\n", stderr); exit(2) }
            _ = NSApplication.shared
            Task { @MainActor in
                do { try await renderSetup(to: args[2]); exit(0) }
                catch { print(error.localizedDescription); exit(1) }
            }
            NSApplication.shared.run()
            return
        }
        if args.count > 1, args[1] == "--render-popover" {
            guard args.count == 4 else { fputs("usage: --render-popover <menubar.json> <dir>\n", stderr); exit(2) }
            _ = NSApplication.shared
            Task { @MainActor in
                do { try renderPopover(from: args[2], to: args[3]); exit(0) }
                catch { print(error.localizedDescription); exit(1) }
            }
            NSApplication.shared.run()
            return
        }
        MenubarApp.main()
    }
}

struct MenubarApp: App {
    @NSApplicationDelegateAdaptor(AppDelegate.self) private var delegate
    private var controller: AppController { delegate.controller }

    var body: some Scene {
        MenuBarExtra {
            Popover(controller: controller, setup: delegate.setup, openSetup: { delegate.setupWindow.show() })
        } label: {
            Text(controller.model.iconText)
                .font(.system(size: 12, weight: .semibold, design: .monospaced))
        }
        .menuBarExtraStyle(.window)
    }
}

@MainActor
final class AppDelegate: NSObject, NSApplicationDelegate {
    let controller = AppController()
    let setup = SetupModel(runner: BundledSetupRunner(), notifications: SystemSetupNotifications(),
                           login: SystemLoginItem(), defaults: SystemSetupDefaults(), bundlePath: Bundle.main.bundlePath)
    lazy var setupWindow = SetupWindowController(model: setup)
    func applicationDidFinishLaunching(_ notification: Notification) {
        Task {
            if setup.isTemporary {
                if setup.launchAction() == .gate { setupWindow.show() }
                return
            }
            UNUserNotificationCenter.current().delegate = controller.notifications
            setup.onPermissionChange = { [weak self] in await self?.controller.refreshPermission() }
            await controller.start()
            if controller.alreadyRunning {
                let alert = NSAlert()
                alert.messageText = "multi-link is already running"
                alert.runModal()
                NSApplication.shared.terminate(nil)
                return
            }
            await setup.refresh()
            if setup.launchAction() == .show { setupWindow.show() }
        }
    }
    func applicationShouldTerminate(_ sender: NSApplication) -> NSApplication.TerminateReply {
        Task {
            await controller.quit()
            sender.reply(toApplicationShouldTerminate: true)
        }
        return .terminateLater
    }
}

private struct Popover: View {
    let controller: AppController
    let setup: SetupModel
    let openSetup: () -> Void
    @Environment(\.colorScheme) private var scheme
    private var palette: BoardPalette { BoardPalette(dark: scheme == .dark) }

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            SetupFinishLine(model: setup, open: openSetup)
            ScrollView {
                RepositoryBlocks(blocks: controller.model.blocks, palette: palette) { row in
                    Task { await controller.activate(row) }
                }
            }
            .frame(maxHeight: 440)
            if controller.model.showsNotificationsOff {
                HStack {
                    Text("Notifications off")
                    Spacer()
                    Button("Open Settings") { controller.openNotificationSettings() }
                    Button { controller.model.dismissNotificationsOff() } label: { Image(systemName: "xmark") }
                        .help("Dismiss")
                }
                .font(.system(size: 11)).padding(12)
            }
            Rectangle().fill(color(palette.line)).frame(height: 1)
            SetupLoginControl(model: setup)
            TimelineView(.periodic(from: .now, by: 1)) { context in
                HStack(alignment: .top, spacing: 4) {
                    Text(controller.model.footer(now: context.date)).fixedSize(horizontal: false, vertical: true)
                    Spacer(minLength: 4)
                    SetupFooterButton(model: setup, open: openSetup)
                    Text("·")
                    Button("Open TUI") { Task { await controller.openTUI() } }
                    Text("·")
                    Button("Quit") { NSApplication.shared.terminate(nil) }
                }
                .font(.system(size: 11)).foregroundStyle(color(palette.dim))
                .buttonStyle(.plain).padding(.horizontal, 12).padding(.vertical, 8)
            }
        }
        .frame(width: 360)
        .foregroundStyle(color(palette.foreground))
        .background(color(palette.background))
        .task { await controller.popoverOpened(); await setup.refresh() }
        .onDisappear { Task { await controller.popoverClosed() } }
    }
}

/// The same list is used by the live popover and the deterministic fixture renderer.
private struct RepositoryBlocks: View {
    let blocks: [RepoBlock]
    let palette: BoardPalette
    var activate: (RowPresentation) -> Void = { _ in }

    var body: some View {
        VStack(alignment: .leading, spacing: 6) {
            ForEach(blocks) { block in
                let style = palette.blockStyle(block)
                VStack(alignment: .leading, spacing: 0) {
                    RepositoryHeader(block.header)
                        .foregroundStyle(color(palette.dim))
                        .padding(.horizontal, 12).padding(.top, 10).padding(.bottom, 2)
                    ForEach(Array(block.rows.enumerated()), id: \.offset) { _, row in
                        SessionRow(row: row, palette: palette) {
                            activate(row)
                        }
                    }
                }
                .background(style.fill.map { color($0) } ?? .clear)
                .overlay {
                    if let outline = style.outline {
                        RoundedRectangle(cornerRadius: 8).strokeBorder(color(outline), lineWidth: 1)
                            .allowsHitTesting(false)
                    }
                }
            }
        }
        .padding(.horizontal, 6)
        .padding(.vertical, 6)
    }
}

@MainActor private func renderPopover(from file: String, to directory: String) throws {
    let data = try Data(contentsOf: URL(fileURLWithPath: file))
    guard case .report(let report) = try WireMessage.decode(data) else {
        throw CocoaError(.fileReadCorruptFile)
    }
    let blocks = report.repos.map(RepoBlock.init)
    let dir = URL(fileURLWithPath: directory, isDirectory: true)
    try FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
    for dark in [false, true] {
        let palette = BoardPalette(dark: dark)
        let view = RepositoryBlocks(blocks: blocks, palette: palette)
            .frame(width: 360)
            .foregroundStyle(color(palette.foreground))
            .background(color(palette.background))
            .environment(\.colorScheme, dark ? .dark : .light)
        let renderer = ImageRenderer(content: view)
        renderer.scale = 2
        guard let image = renderer.cgImage,
              let png = NSBitmapImageRep(cgImage: image).representation(using: .png, properties: [:]) else {
            throw CocoaError(.fileWriteUnknown)
        }
        let output = dir.appendingPathComponent("popover-\(dark ? "dark" : "light").png")
        try png.write(to: output)
        print(output.lastPathComponent)
    }
}

private struct SessionRow: View {
    let row: RowPresentation
    let palette: BoardPalette
    let activate: () -> Void
    @State private var hovering = false

    var body: some View {
        Button(action: activate) {
            HStack(alignment: .firstTextBaseline, spacing: 6) {
                Text(row.symbol).foregroundStyle(color(palette.color(row.tint))).frame(width: 14)
                (Text(row.labelPrefix)
                    + Text(row.toolName ?? "").foregroundColor(palette.toolColor(row).map { color($0) } ?? color(palette.foreground))
                    + Text(row.labelSuffix))
                    .lineLimit(1).truncationMode(.tail).layoutPriority(1)
                Spacer(minLength: 0)
                Text(row.phrase).font(.system(size: 11)).monospacedDigit()
                    .foregroundStyle(color(palette.phraseColor(row)))
                    .lineLimit(1).fixedSize(horizontal: true, vertical: false).layoutPriority(2)
            }
            .font(.system(size: 12))
            .padding(.leading, row.isChild ? 26 : 12).padding(.trailing, 12).padding(.vertical, 3)
            .contentShape(Rectangle())
            .background(hovering ? color(palette.selection) : .clear)
        }
        .buttonStyle(.plain)
        .onHover { hovering = $0 }
        .help(row.action.title)
        .accessibilityLabel("\(row.label), \(row.phrase), \(row.action.title)")
    }
}

private func color(_ rgb: UInt32) -> Color {
    Color(red: Double((rgb >> 16) & 255) / 255, green: Double((rgb >> 8) & 255) / 255,
          blue: Double(rgb & 255) / 255)
}
