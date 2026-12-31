import AppKit
import Foundation
import UserNotifications

/// System effects live here; views only render the model and forward user actions.
@MainActor
public final class AppController {
    public let model = MenubarModel()
    // UNUserNotificationCenter keeps a weak delegate: retain it for the app's lifetime.
    public lazy var notifications = CompletionNotifications(activate: { [weak self] parent in
        await self?.activateCompletion(parent: parent)
    })
    private var watcher: Watcher?
    private var binary: String?
    private var started = false
    private var quitting = false

    private let resolveBinary: @MainActor () -> BinaryResolution
    private let runAction: @MainActor (String, [String]) async throws -> CommandOutput
    private let permission: any NotificationPermission
    private let instanceLock: InstanceLock
    public private(set) var alreadyRunning = false

    public init(
        resolveBinary: @escaping @MainActor () -> BinaryResolution = {
            BinaryLookup().resolve(savedPath: UserDefaults.standard.string(forKey: "multiLinkBinary"))
        },
        permission: any NotificationPermission = SystemNotificationPermission(),
        runAction: @escaping @MainActor (String, [String]) async throws -> CommandOutput = MenubarActions.run,
        lockPath: String = FileManager.default.homeDirectoryForCurrentUser
            .appendingPathComponent(".multi-link/menubar.lock").path
    ) {
        self.runAction = runAction
        self.resolveBinary = resolveBinary
        self.permission = permission
        self.instanceLock = InstanceLock(path: lockPath)
    }

    public func start() async {
        guard !started, !quitting else { return }
        started = true
        guard instanceLock.acquire() else {
            alreadyRunning = true
            model.actionNotice = "multi-link is already running"
            return
        }
        model.onCompletion = { [weak self] event in
            guard let self else { return }
            Task {
                do { try await self.notifications.deliver(event) }
                catch { self.model.actionNotice = "notification failed: \(error.localizedDescription)" }
            }
        }
        let permission = ReportingPermission(model: model, source: permission)
        switch resolveBinary() {
        case .notFound(let paths):
            model.receive(.status(.notFound(paths)))
            _ = await permission.canDeliver()
        case .found(let path):
            binary = path
            let watcher = Watcher(binary: path, permission: permission) { [weak model] update in
                await model?.receive(update)
            }
            self.watcher = watcher
            await watcher.start()
        }
    }

    public func refreshPermission() async {
        if let watcher { await watcher.refreshPermission() }
        else { model.updatePermission(await permission.canDeliver()) }
    }

    public func popoverOpened() async {
        await watcher?.setPopoverOpen(true)
        await watcher?.refreshPermission()
    }

    public func popoverClosed() async { await watcher?.setPopoverOpen(false) }

    public func activate(_ row: RowPresentation) async {
        switch row.action {
        case .copy:
            NSPasteboard.general.clearContents()
            NSPasteboard.general.setString(row.id, forType: .string)
            model.actionNotice = "copied id"
        case .open:
            guard let binary else { return }
            do {
                let result = try await MenubarActions.run(binary: binary, arguments: MenubarActions.openArguments(id: row.id))
                model.actionNotice = MenubarActions.result(status: result.status, stdout: result.stdout,
                                                          stderr: result.stderr, opens: row.opens)
            } catch { model.actionNotice = error.localizedDescription }
        }
    }

    public func activateCompletion(parent: String) async {
        // Notification callbacks can precede start() on a cold launch.
        let path: String
        if let binary { path = binary }
        else if case .found(let resolved) = resolveBinary() { path = resolved }
        else { model.actionNotice = "multi-link not found"; return }
        do {
            let result = try await runAction(path, MenubarActions.openArguments(id: parent))
            model.actionNotice = MenubarActions.result(status: result.status, stdout: result.stdout,
                                                      stderr: result.stderr, opens: nil)
        } catch { model.actionNotice = error.localizedDescription }
    }

    public func openTUI() async {
        guard let binary else { model.actionNotice = "multi-link not found"; return }
        do {
            let result = try await MenubarActions.run(binary: "/usr/bin/osascript", arguments: MenubarActions.tuiArguments(binary: binary))
            model.actionNotice = MenubarActions.tuiResult(result)
        } catch { model.actionNotice = "could not open TUI: \(error.localizedDescription)" }
    }

    public func openNotificationSettings() {
        NSWorkspace.shared.open(URL(string: MenubarActions.notificationSettings)!)
        model.dismissNotificationsOff()
    }

    public func quit() async {
        quitting = true
        await watcher?.quit()
        instanceLock.release()
    }
}

private struct ReportingPermission: NotificationPermission {
    let model: MenubarModel
    let source: any NotificationPermission
    func canDeliver() async -> Bool {
        let allowed = await source.canDeliver()
        await model.updatePermission(allowed)
        return allowed
    }
}
