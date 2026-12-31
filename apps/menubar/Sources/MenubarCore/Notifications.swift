import Foundation
import UserNotifications

public final class CompletionNotifications: NSObject, UNUserNotificationCenterDelegate, Sendable {
    public static let presentationOptions: UNNotificationPresentationOptions = [.banner, .sound]
    private let activate: @Sendable (String) async -> Void
    private let submit: @Sendable (UNNotificationRequest) async throws -> Void

    public init(submit: @escaping @Sendable (UNNotificationRequest) async throws -> Void = {
        try await UNUserNotificationCenter.current().add($0)
    }, activate: @escaping @Sendable (String) async -> Void = { _ in }) {
        self.activate = activate
        self.submit = submit
    }

    public static func request(_ event: Completion) -> UNNotificationRequest {
        let content = UNMutableNotificationContent()
        content.title = event.title ?? event.step.map { "codex finished (\($0))" } ?? "codex finished"
        content.subtitle = event.subtitle ?? ""
        content.body = event.body ?? event.said ?? ""
        if let parent = event.parent { content.userInfo["parent"] = parent }
        content.sound = .default
        return UNNotificationRequest(identifier: event.run, content: content, trigger: nil)
    }

    public func respond(action: String, parent: String?) async {
        guard action == UNNotificationDefaultActionIdentifier, let parent, !parent.isEmpty else { return }
        await activate(parent)
    }

    public func userNotificationCenter(_ center: UNUserNotificationCenter,
                                       didReceive response: UNNotificationResponse) async {
        await respond(action: response.actionIdentifier,
                      parent: response.notification.request.content.userInfo["parent"] as? String)
    }

    public func deliver(_ event: Completion) async throws { try await submit(Self.request(event)) }

    public func userNotificationCenter(_ center: UNUserNotificationCenter,
                                       willPresent notification: UNNotification) async -> UNNotificationPresentationOptions {
        Self.presentationOptions
    }
}
