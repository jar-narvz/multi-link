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
        // Before any await: a click that starts the app is delivered right after launch.
        if !setup.isTemporary { UNUserNotificationCenter.current().delegate = controller.notifications }
        Task {
            if setup.isTemporary {
                if setup.launchAction() == .gate { setupWindow.show() }
                return
            }
            setup.onPermissionChange = { [weak self] in await self?.controller.refreshPermission() }
            await controller.start()
            if controller.alreadyRunning {
                NSApplication.shared.activate(ignoringOtherApps: true)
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
    @State private var screenHeight: CGFloat = 800

    private func updateScreenHeight() {
        let screen = NSScreen.screens.first { $0.frame.contains(NSEvent.mouseLocation) } ?? NSScreen.main
        screenHeight = screen?.visibleFrame.height ?? 800
    }

    var body: some View {
        TerminalPopover(model: controller.model, setup: setup,
                        screenHeight: screenHeight, openSetup: openSetup,
                        activate: { row in Task { await controller.activate(row) } },
                        openTUI: { Task { await controller.openTUI() } },
                        openSettings: { controller.openNotificationSettings() })
        .onAppear { updateScreenHeight() }
        .onReceive(NotificationCenter.default.publisher(for: NSApplication.didChangeScreenParametersNotification)) { _ in
            updateScreenHeight()
        }
        .task { await controller.popoverOpened(); await setup.refresh() }
        .onDisappear { Task { await controller.popoverClosed() } }
    }
}

/// The complete surface is shared by MenuBarExtra and --render-popover, including chrome.
/// Rendering removes only the scroll viewport so a fixture can show its entire content.
private struct TerminalPopover: View {
    let model: MenubarModel
    var setup: SetupModel? = nil
    var now: Date? = nil
    var screenHeight: CGFloat? = nil
    var openSetup: () -> Void = {}
    var activate: (RowPresentation) -> Void = { _ in }
    var openTUI: () -> Void = {}
    var openSettings: () -> Void = {}
    @Environment(\.colorScheme) private var scheme
    @State private var contentHeight: CGFloat = 0
    @State private var headerHeight: CGFloat = 0
    @State private var footerHeight: CGFloat = 0
    private var palette: BoardPalette { BoardPalette(dark: scheme == .dark) }

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            header
                .padding(.horizontal, 12).padding(.top, 10)
                .onGeometryChange(for: CGFloat.self) { $0.size.height } action: { headerHeight = $0 }
            if let screenHeight {
                ScrollView {
                    repositories
                        .fixedSize(horizontal: false, vertical: true)
                        .onGeometryChange(for: CGFloat.self) { $0.size.height } action: { contentHeight = $0 }
                }
                // A ceiling alone accepts a smaller host proposal. Keep the measured explicit height.
                .frame(height: PopoverSizing.listHeight(content: contentHeight, screen: screenHeight,
                                                       header: headerHeight, footer: footerHeight))
            } else {
                repositories
            }
            footer
                .onGeometryChange(for: CGFloat.self) { $0.size.height } action: { footerHeight = $0 }
        }
        .font(.system(size: 12, design: .monospaced))
        .buttonStyle(.plain)
        .foregroundStyle(color(palette.foreground))
        .frame(width: PopoverSizing.width)
        .fixedSize(horizontal: false, vertical: true)
        .background(color(palette.background))
        .clipShape(RoundedRectangle(cornerRadius: 8))
    }

    private var header: some View {
        HStack(alignment: .top, spacing: 8) {
            CountFlow(spacing: 14) {
                Text("multi-link").fontWeight(.semibold).frame(height: 19)
                ForEach(StatusCount.items(model.report?.statuses)) { count in
                    Text(count.summary).foregroundStyle(color(palette.color(count.tint)))
                        .fixedSize().frame(height: 19)
                }
            }
            Spacer(minLength: 0)
            CheckedAge(model: model, now: now).foregroundStyle(color(palette.dim))
                .fixedSize().frame(height: 19)
        }
    }

    private var repositories: some View {
        VStack(alignment: .leading, spacing: 20) {
            if model.blocks.isEmpty {
                Text("No recent sessions").foregroundStyle(color(palette.dim)).frame(height: 19)
            } else {
                ForEach(model.blocks) { block in
                    RepositoryBox(block: block, palette: palette, activate: activate)
                }
            }
        }
        .padding(.horizontal, 12).padding(.top, 20)
    }

    private var footer: some View {
        VStack(alignment: .leading, spacing: 0) {
            if model.showsNotificationsOff {
                CountFlow(spacing: 12) {
                    Text("Notifications off").foregroundStyle(color(palette.warn))
                    Button("Open Settings", action: openSettings)
                    Button("dismiss") { model.dismissNotificationsOff() }.help("Dismiss")
                }.padding(.bottom, 8)
            }
            if let notice = model.watcherNotice {
                Text(notice).foregroundStyle(color(palette.dim))
                    .fixedSize(horizontal: false, vertical: true).padding(.bottom, 8)
            }
            Rectangle().fill(color(palette.line)).frame(height: 1).padding(.bottom, 8)
            FooterColumns {
                HStack(spacing: 18) {
                    Button {
                        if let setup { Task { await setup.setLoginEnabled(!setup.loginEnabled) } }
                    } label: {
                        Text("[\(setup.map { $0.loginEnabled ? "x" : " " } ?? "-")] open at login")
                    }
                    .foregroundStyle(color(palette.dim))
                    .disabled(setup?.isTemporary == true || setup?.busy == true)
                    .help("Open multi-link at login")
                    .accessibilityLabel("Open at login, \(setup.map { $0.loginEnabled ? "enabled" : "disabled" } ?? "unavailable in fixture")")
                    Button(setup?.menuTitle ?? "setup", action: openSetup)
                        .foregroundStyle(color((setup?.remaining ?? 0) > 0 ? palette.warn : palette.dim))
                        .help("Hooks, notifications and Use in Terminal")
                }.fixedSize()
                HStack(spacing: 21) {
                    Button("open tui", action: openTUI).fontWeight(.semibold)
                    Button("quit") { NSApplication.shared.terminate(nil) }.foregroundStyle(color(palette.dim))
                }.fixedSize()
            }
            .frame(minHeight: 19, alignment: .leading)
            if let setup {
                if setup.loginStatus == .requiresApproval {
                    Text("macOS wants you to approve it in Login Items.").foregroundStyle(color(palette.dim))
                    Button("Open Login Items Settings") { setup.openLoginSettings() }
                }
                if setup.loginStatus == .unknown {
                    Text("Login item status is unavailable.").foregroundStyle(color(palette.dim))
                }
                if let error = setup.loginError { Text(error).foregroundStyle(color(palette.warn)) }
            }
        }
        .padding(.horizontal, 12).padding(.top, 12).padding(.bottom, 10)
    }
}

/// The live clock invalidates only its age text; fixture renders use their fixed report time.
private struct CheckedAge: View {
    let model: MenubarModel
    let now: Date?

    var body: some View {
        if let now {
            Text(model.checkedAge(now: now))
        } else {
            TimelineView(.periodic(from: .now, by: 1)) { context in
                Text(model.checkedAge(now: context.date))
            }
        }
    }
}

/// Wrap whole count phrases rather than cutting a count or a word.
private struct CountFlow: Layout {
    var spacing: CGFloat

    private func positions(_ subviews: Subviews, width: CGFloat) -> (points: [CGPoint], size: CGSize) {
        var points: [CGPoint] = []
        var x: CGFloat = 0, y: CGFloat = 0, lineHeight: CGFloat = 19, usedWidth: CGFloat = 0
        for view in subviews {
            let size = view.sizeThatFits(.unspecified)
            if x > 0, x + size.width > width {
                x = 0
                y += lineHeight
                lineHeight = 19
            }
            points.append(CGPoint(x: x, y: y))
            usedWidth = max(usedWidth, x + size.width)
            x += size.width + spacing
            lineHeight = max(lineHeight, size.height)
        }
        return (points, CGSize(width: usedWidth, height: y + lineHeight))
    }

    func sizeThatFits(proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) -> CGSize {
        let size = positions(subviews, width: proposal.width ?? .infinity).size
        return CGSize(width: proposal.width ?? size.width, height: size.height)
    }

    func placeSubviews(in bounds: CGRect, proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) {
        let layout = positions(subviews, width: bounds.width)
        for (view, point) in zip(subviews, layout.points) {
            view.place(at: CGPoint(x: bounds.minX + point.x, y: bounds.minY + point.y),
                       anchor: .topLeading, proposal: .unspecified)
        }
    }
}

/// Keep the actions against the right edge, wrapping them together if setup needs the space.
private struct FooterColumns: Layout {
    func sizeThatFits(proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) -> CGSize {
        let left = subviews[0].sizeThatFits(.unspecified)
        let right = subviews[1].sizeThatFits(.unspecified)
        let width = proposal.width ?? left.width + right.width + 12
        return CGSize(width: width, height: left.width + right.width + 12 <= width ? 19 : 38)
    }
    func placeSubviews(in bounds: CGRect, proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) {
        let left = subviews[0].sizeThatFits(.unspecified)
        let right = subviews[1].sizeThatFits(.unspecified)
        subviews[0].place(at: .init(x: bounds.minX, y: bounds.minY), anchor: .topLeading, proposal: .unspecified)
        subviews[1].place(at: .init(x: bounds.maxX - right.width,
            y: bounds.minY + (left.width + right.width + 12 <= bounds.width ? 0 : 19)),
            anchor: .topLeading, proposal: .unspecified)
    }
}

private struct RepositoryBox: View {
    let block: RepoBlock
    let palette: BoardPalette
    let activate: (RowPresentation) -> Void

    private var counts: some View {
        CountFlow(spacing: 7) {
            ForEach(Array(block.counts.enumerated()), id: \.element.id) { index, count in
                HStack(spacing: 7) {
                    if index > 0 { Text("·").foregroundStyle(color(palette.dim)) }
                    Text(count.text).foregroundStyle(color(palette.color(count.tint)))
                }.fixedSize().frame(height: 19)
            }
        }
        .padding(.horizontal, block.countsInset).background(color(palette.background))
    }

    var body: some View {
        let style = palette.blockStyle(block)
        BoxLayout {
            Text(block.header).fontWeight(.semibold)
                .lineLimit(1).truncationMode(.tail).padding(.horizontal, 6)
                .background(color(palette.background))
            Text(block.step ?? "").foregroundStyle(color(palette.dim))
                .lineLimit(1).truncationMode(.tail)
                .padding(.trailing, block.step == nil ? 0 : 6)
                .background(color(palette.background)).clipped()
                .opacity(block.step == nil ? 0 : 1)
            counts
            VStack(alignment: .leading, spacing: 0) {
                ForEach(Array(block.items.enumerated()), id: \.element.id) { index, item in
                    if let row = item.session {
                        SessionRow(row: row, palette: palette) { activate(row) }
                            .padding(.top, index == 0 ? 0 : 6)
                    } else if let phrase = item.phrase {
                        SubagentRow(item: item, phrase: phrase, palette: palette).padding(.top, 6)
                    } else {
                        Text(item.text).foregroundStyle(color(palette.dim))
                            .lineLimit(1).truncationMode(.tail)
                            .frame(maxWidth: .infinity, minHeight: 19, alignment: .leading)
                            .padding(.leading, 16 + CGFloat(min(3, max(0, item.depth))) * 14).help(item.text).accessibilityLabel(item.text)
                    }
                }
            }
        }
        .background {
            Rectangle().strokeBorder(color(style.outline ?? palette.line),
                style: StrokeStyle(lineWidth: 1, dash: style.dashed ? [4, 3] : []))
        }
        .help([block.header, block.step, block.counts.map(\.text).joined(separator: " · ")]
            .compactMap { $0 }.joined(separator: ", "))
        .accessibilityElement(children: .contain)
        .accessibilityLabel([block.header, block.step, block.counts.map(\.text).joined(separator: " · ")]
            .compactMap { $0 }.joined(separator: ", "))
    }
}

/// The border is drawn behind the header's background cutouts. Counts move inside when
/// the name and counts cannot share the top line; only then do the counts wrap.
private struct BoxLayout: Layout {
    private func widths(_ subviews: Subviews, width: CGFloat) -> TerminalColumns.HeaderWidths {
        TerminalColumns.header(width: max(0, width - 16), name: subviews[0].sizeThatFits(.unspecified).width,
            step: subviews[1].sizeThatFits(.unspecified).width,
            counts: subviews[2].sizeThatFits(.unspecified).width)
    }
    func sizeThatFits(proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) -> CGSize {
        let width = proposal.width ?? 408
        let plan = widths(subviews, width: width)
        let countHeight = plan.countsBelow ? subviews[2].sizeThatFits(.init(width: width - 20, height: nil)).height + 6 : 0
        let body = subviews[3].sizeThatFits(.init(width: width - 22, height: nil))
        return CGSize(width: width, height: 15 + countHeight + body.height + 10)
    }
    func placeSubviews(in bounds: CGRect, proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) {
        let plan = widths(subviews, width: bounds.width)
        let lineMiddle = bounds.minY
        subviews[0].place(at: .init(x: bounds.minX + 8, y: lineMiddle), anchor: .leading,
                          proposal: .init(width: plan.name, height: 19))
        subviews[1].place(at: .init(x: bounds.minX + 8 + plan.name, y: lineMiddle), anchor: .leading,
                          proposal: .init(width: plan.step, height: 19))
        let countWidth = plan.countsBelow ? bounds.width - 20 : subviews[2].sizeThatFits(.unspecified).width
        let countSize = subviews[2].sizeThatFits(.init(width: countWidth, height: nil))
        subviews[2].place(at: .init(x: plan.countsBelow ? bounds.minX + 10 : bounds.maxX - 8 - countWidth,
                                   y: plan.countsBelow ? bounds.minY + 15 + countSize.height / 2 : lineMiddle), anchor: .leading,
                          proposal: .init(width: countWidth, height: countSize.height))
        subviews[3].place(at: .init(x: bounds.minX + 11,
                                   y: bounds.minY + 15 + (plan.countsBelow ? countSize.height + 6 : 0)),
                          anchor: .topLeading, proposal: .init(width: bounds.width - 22, height: nil))
    }
}

private struct SessionRow: View {
    let row: RowPresentation
    let palette: BoardPalette
    let activate: () -> Void
    @State private var hovering = false

    var body: some View {
        Button(action: activate) {
            VStack(alignment: .leading, spacing: 0) {
                SessionColumns(child: row.isChild, depth: row.depth) {
                    Text(row.nested ? "└" : "").foregroundStyle(color(palette.dim))
                    Text(row.isChild && !row.nested ? "" : row.symbol).foregroundStyle(color(palette.color(row.tint)))
                    (Text(row.nested ? "" : row.labelPrefix).foregroundColor(color(palette.dim))
                        + Text(row.toolName ?? "").foregroundColor(color(palette.toolColor(row) ?? palette.foreground)))
                    HStack(spacing: 0) {
                        Text(row.titleText).lineLimit(1).truncationMode(.tail)
                        if !row.titleSuffix.isEmpty { Text(row.titleSuffix).fixedSize() }
                    }
                    .foregroundStyle(color(row.status == "idle" ? palette.dim : palette.foreground))
                    Text(row.phrase).foregroundStyle(color(palette.phraseColor(row))).fixedSize()
                }
                if row.status == "needs_you", let detail = row.detail, !detail.isEmpty {
                    Text("“\(detail)”").foregroundStyle(color(palette.dim))
                        .lineLimit(1).truncationMode(.tail)
                        .padding(.leading, 16 + (row.nested ? CGFloat(min(3, row.depth)) * 14 + 14 : 0))
                        .frame(maxWidth: .infinity, minHeight: 19, alignment: .leading)
                }
            }
            .contentShape(Rectangle())
            .background(hovering ? color(palette.selection) : .clear)
        }
        .buttonStyle(.plain)
        .onHover { hovering = $0 }
        .help(row.accessibilityText)
        .accessibilityLabel(row.accessibilityText)
    }
}

/// The nested-row look without a button: there is nothing to open or copy.
private struct SubagentRow: View {
    let item: RepoItem
    let phrase: String
    let palette: BoardPalette

    var body: some View {
        let widths = TerminalColumns.row(width: 0, phrase: 0, depth: item.depth)
        HStack(spacing: 0) {
            Text("└").foregroundStyle(color(palette.dim))
                .frame(width: widths.branch, alignment: .leading)
            Text("●").foregroundStyle(color(palette.color(.working)))
                .frame(width: widths.glyph, alignment: .leading)
            Text(item.text).lineLimit(1).truncationMode(.tail)
            Spacer(minLength: 8)
            Text(phrase).foregroundStyle(color(palette.color(.working))).fixedSize()
        }
        .padding(.leading, widths.indent)
        .frame(height: 19)
        .help(item.accessibilityText)
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(item.accessibilityText)
    }
}

private struct SessionColumns: Layout {
    let child: Bool
    let depth: Int
    func sizeThatFits(proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) -> CGSize {
        CGSize(width: proposal.width ?? 386, height: 19)
    }
    func placeSubviews(in bounds: CGRect, proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) {
        let widths = TerminalColumns.row(width: bounds.width, phrase: subviews[4].sizeThatFits(.unspecified).width, child: child, depth: depth)
        let sizes = [widths.branch, widths.glyph, widths.tool, widths.title, widths.phrase]
        var x = bounds.minX + widths.indent
        for index in 0..<5 {
            let inset = index == 3 ? widths.titleInset : 0
            subviews[index].place(at: .init(x: x + inset, y: bounds.midY), anchor: .leading,
                                 proposal: .init(width: max(0, sizes[index] - inset), height: 19))
            x += sizes[index] + (index == 3 ? 8 : 0)
        }
    }
}

@MainActor private func renderPopover(from file: String, to directory: String) throws {
    let data = try Data(contentsOf: URL(fileURLWithPath: file))
    guard case .report(let report) = try WireMessage.decode(data) else {
        throw CocoaError(.fileReadCorruptFile)
    }
    let model = MenubarModel()
    model.receive(.line(.report(report)))
    let formatter = ISO8601DateFormatter()
    formatter.formatOptions = [.withInternetDateTime, .withFractionalSeconds]
    let now = formatter.date(from: report.now) ?? .distantPast
    let dir = URL(fileURLWithPath: directory, isDirectory: true)
    try FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
    for dark in [false, true] {
        let view = TerminalPopover(model: model, now: now)
            .environment(\.colorScheme, dark ? .dark : .light)
        let renderer = ImageRenderer(content: view)
        renderer.scale = 2
        guard let image = renderer.cgImage,
              let png = NSBitmapImageRep(cgImage: image).representation(using: .png, properties: [:]) else {
            throw CocoaError(.fileWriteUnknown)
        }
        let output = dir.appendingPathComponent("popover-\(dark ? "dark" : "light").png")
        try png.write(to: output)
        print(output.path)
    }
}

private func color(_ rgb: UInt32) -> Color {
    Color(red: Double((rgb >> 16) & 255) / 255, green: Double((rgb >> 8) & 255) / 255,
          blue: Double(rgb & 255) / 255)
}
