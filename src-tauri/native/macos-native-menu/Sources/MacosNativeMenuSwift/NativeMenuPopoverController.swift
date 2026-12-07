import AppKit
import Combine
import SwiftUI

@MainActor
final class NativeMenuPopoverController: NSObject, ObservableObject {
    static let shared = NativeMenuPopoverController()

    @Published private(set) var snapshot: NativeMenuSnapshot?
    @Published private(set) var selectedPlatformId: String = ""
    @Published private(set) var viewedAccountIds: [String: String] = [:]
    @Published private(set) var refreshingPlatformId: String?
    @Published private(set) var refreshingAccountId: String?
    @Published private(set) var isContentScrollable: Bool = false

    private static let statusItemToggleSuppressionWindow: TimeInterval = 0.35

    private weak var statusItem: NSStatusItem?
    private var panel: NativeMenuFloatingPanel?
    private var lastAnchorScreenRect: NSRect?
    private var lastAnchorScreen: NativeMenuScreenGeometry?
    private var suppressToggleUntil: Date?
    private var globalMouseMonitor: Any?
    private var localMouseMonitor: Any?
    private var localKeyMonitor: Any?
    private var workspaceObservers: [NSObjectProtocol] = []
    private var appObservers: [NSObjectProtocol] = []
    private var refreshStartedAt: Date?
    private var clearRefreshTask: Task<Void, Never>?

    var isPanelVisible: Bool {
        self.panel?.isVisible ?? false
    }

    func toggle(snapshotJSON: String, statusItemPointer: UnsafeMutableRawPointer) {
        let statusItem = Unmanaged<NSStatusItem>.fromOpaque(statusItemPointer).takeUnretainedValue()
        self.statusItem = statusItem

        if self.consumeToggleSuppressionIfActive() {
            self.clearStatusItemHighlightSoon()
            return
        }

        if self.isPanelVisible {
            self.closePanel()
            return
        }

        guard let snapshot = self.decodeSnapshot(from: snapshotJSON) else { return }

        // 打开面板：若配置了菜单栏额度平台，强制选中该平台与当前账号。
        self.apply(snapshot: snapshot, preferSnapshotSelection: snapshot.shouldPreferSelectedPlatform)
        self.ensurePanel()
        self.presentPanel()
    }

    func selectPlatform(id: String) {
        guard let snapshot, snapshot.platforms.contains(where: { $0.id == id }) else {
            return
        }

        self.selectedPlatformId = id
        if self.viewedAccountIds[id] == nil,
           let platform = snapshot.platforms.first(where: { $0.id == id }),
           let initialAccountId = platform.currentOrFirstAccountId
        {
            self.viewedAccountIds[id] = initialAccountId
        }
        self.resizeVisiblePanelIfNeeded()
    }

    func moveViewedAccount(delta: Int) {
        guard let platform = self.selectedPlatform, !platform.cards.isEmpty else {
            return
        }

        let currentId = self.viewedAccountIds[platform.id] ?? platform.currentOrFirstAccountId
        let currentIndex = platform.cards.firstIndex(where: { $0.id == currentId }) ?? 0
        let total = platform.cards.count
        let nextIndex = (currentIndex + delta + total) % total
        self.viewedAccountIds[platform.id] = platform.cards[nextIndex].id
        self.resizeVisiblePanelIfNeeded()
    }

    func jumpToRecommendedAccount() {
        guard let platform = self.selectedPlatform,
              let recommendedId = platform.recommended_account_id,
              platform.cards.contains(where: { $0.id == recommendedId })
        else {
            return
        }
        self.viewedAccountIds[platform.id] = recommendedId
        self.resizeVisiblePanelIfNeeded()
    }

    func jumpBackToCurrentAccount() {
        guard let platform = self.selectedPlatform,
              let currentId = platform.current_account_id,
              platform.cards.contains(where: { $0.id == currentId })
        else {
            return
        }
        self.viewedAccountIds[platform.id] = currentId
        self.resizeVisiblePanelIfNeeded()
    }

    func dispatch(action: NativeRustAction) {
        switch action {
        case .refresh:
            guard let platform = self.selectedPlatform else { return }
            let accountId = self.viewedCard?.id
            guard !self.isRefreshing(platformId: platform.id, accountId: accountId) else { return }
            self.beginRefresh(platformId: platform.id, accountId: accountId)
            dispatchRustMenuAction(
                action: "refresh",
                platformId: platform.id,
                accountId: accountId
            )
        case .switchAccount:
            guard let platform = self.selectedPlatform, let viewedCard = self.viewedCard else { return }
            self.closePanel()
            dispatchRustMenuAction(action: "switch", platformId: platform.id, accountId: viewedCard.id)
        case .openDetails:
            guard let platform = self.selectedPlatform else { return }
            self.closePanel()
            dispatchRustMenuAction(action: "open_details", platformId: platform.id)
        case .viewAllAccounts:
            guard let platform = self.selectedPlatform else { return }
            self.closePanel()
            dispatchRustMenuAction(action: "view_all_accounts", platformId: platform.id)
        case .openCockpitTools:
            self.closePanel()
            dispatchRustMenuAction(action: "open_cockpit_tools")
        case .settings:
            self.closePanel()
            dispatchRustMenuAction(action: "settings")
        case .quit:
            self.closePanel()
            dispatchRustMenuAction(action: "quit")
        }
    }

    var selectedPlatform: NativeMenuPlatform? {
        guard let snapshot else {
            return nil
        }
        return snapshot.platforms.first(where: { $0.id == self.selectedPlatformId }) ?? snapshot.platforms.first
    }

    var viewedCard: NativeMenuAccountCard? {
        guard let platform = self.selectedPlatform else {
            return nil
        }
        let viewedId = self.viewedAccountIds[platform.id] ?? platform.currentOrFirstAccountId
        return platform.cards.first(where: { $0.id == viewedId }) ?? platform.cards.first
    }

    func isViewingCurrentAccount(for platform: NativeMenuPlatform) -> Bool {
        let viewedId = self.viewedAccountIds[platform.id] ?? platform.currentOrFirstAccountId
        return viewedId == platform.current_account_id
    }

    func shouldShowRecommendedAction(for platform: NativeMenuPlatform) -> Bool {
        self.isViewingCurrentAccount(for: platform)
            && platform.recommended_account_id != nil
            && platform.recommended_account_id != platform.current_account_id
    }

    func shouldShowBackAction(for platform: NativeMenuPlatform) -> Bool {
        !self.isViewingCurrentAccount(for: platform) && platform.current_account_id != nil
    }

    func shouldShowSwitchAction(for platform: NativeMenuPlatform) -> Bool {
        !self.isViewingCurrentAccount(for: platform) && self.viewedCard != nil
    }

    func isRefreshing(platformId: String, accountId: String?) -> Bool {
        self.refreshingPlatformId == platformId && self.refreshingAccountId == accountId
    }

    func update(snapshotJSON: String) {
        guard let snapshot = self.decodeSnapshot(from: snapshotJSON) else { return }
        // 面板已打开时的增量刷新：保留用户正在浏览的平台/账号。
        self.apply(snapshot: snapshot, preferSnapshotSelection: false)
        self.finishRefreshIfNeeded()
        self.resizeVisiblePanelIfNeeded()
    }

    func closePanel() {
        self.removeDismissMonitors()
        if let panel = self.panel, panel.isVisible {
            panel.orderOut(nil)
        }
        self.clearStatusItemHighlight()
        if let button = self.statusItem?.button {
            syncTrayClickTargetFrameSoon(for: button)
        }
    }

    func markStatusItemDismissal(at now: Date = Date()) {
        self.suppressToggleUntil = now.addingTimeInterval(Self.statusItemToggleSuppressionWindow)
    }

    func consumeToggleSuppressionIfActive(at now: Date = Date()) -> Bool {
        guard let suppressUntil = self.suppressToggleUntil else {
            return false
        }
        self.suppressToggleUntil = nil
        return now < suppressUntil
    }

    private func decodeSnapshot(from json: String) -> NativeMenuSnapshot? {
        guard let data = json.data(using: .utf8) else { return nil }
        do {
            return try JSONDecoder().decode(NativeMenuSnapshot.self, from: data)
        } catch {
            return nil
        }
    }

    func apply(snapshot: NativeMenuSnapshot, preferSnapshotSelection: Bool) {
        self.snapshot = snapshot

        let validPlatformIds = Set(snapshot.platforms.map(\.id))
        if preferSnapshotSelection
            || !validPlatformIds.contains(self.selectedPlatformId)
            || self.selectedPlatformId.isEmpty
        {
            self.selectedPlatformId = snapshot.selected_platform_id
        }

        var nextViewedAccountIds = self.viewedAccountIds
        for platform in snapshot.platforms {
            // 打开面板且需要跟随菜单栏配置时：该平台强制回到「当前账号」。
            if preferSnapshotSelection, platform.id == snapshot.selected_platform_id {
                if let currentId = platform.currentOrFirstAccountId {
                    nextViewedAccountIds[platform.id] = currentId
                } else {
                    nextViewedAccountIds.removeValue(forKey: platform.id)
                }
                continue
            }

            let currentViewedId = nextViewedAccountIds[platform.id]
            if let currentViewedId,
               platform.cards.contains(where: { $0.id == currentViewedId })
            {
                continue
            }

            if let fallback = platform.currentOrFirstAccountId {
                nextViewedAccountIds[platform.id] = fallback
            } else {
                nextViewedAccountIds.removeValue(forKey: platform.id)
            }
        }
        self.viewedAccountIds = nextViewedAccountIds
    }

    private func ensurePanel() {
        guard self.panel == nil else { return }
        let panel = NativeMenuFloatingPanel(rootView: NativeMenuPanelRootView(controller: self))
        panel.onRequestClose = { [weak self] in
            self?.closePanel()
        }
        self.panel = panel
    }

    private func presentPanel() {
        guard let panel = self.panel, let button = self.statusItem?.button else {
            return
        }

        let screens = NSScreen.screens.map {
            NativeMenuScreenGeometry(frame: $0.frame, visibleFrame: $0.visibleFrame)
        }
        let candidateFrames = NSApp.windows
            .filter { $0.isVisible && NSStringFromClass(type(of: $0)).contains("StatusBarWindow") }
            .map(\.frame)

        guard let resolved = NativeMenuPanelLayout.resolveAnchorRect(
            buttonRect: self.currentStatusButtonScreenRect(),
            candidateStatusWindowFrames: candidateFrames,
            mouseLocation: NSEvent.mouseLocation,
            screens: screens,
            fallbackButtonWidth: button.bounds.width,
            fallbackButtonHeight: button.bounds.height,
            systemMenuBarThickness: NSStatusBar.system.thickness
        ) else {
            return
        }

        let contentHeight = self.measurePanelContentHeight()
        let layout = NativeMenuPanelLayout.panelFrame(
            anchorRect: resolved.anchorRect,
            contentHeight: contentHeight,
            isRightToLeft: button.userInterfaceLayoutDirection == .rightToLeft,
            screen: resolved.screen,
            systemMenuBarThickness: NSStatusBar.system.thickness
        )

        self.isContentScrollable = layout.isScrollable
        self.lastAnchorScreenRect = resolved.anchorRect
        self.lastAnchorScreen = resolved.screen

        self.clearStatusItemHighlightSoon()
        panel.setFrame(layout.frame, display: true)
        panel.orderFrontRegardless()
        panel.invalidateShadow()
        self.installDismissMonitors()
        DispatchQueue.main.async { [weak self, weak panel] in
            guard let self, let panel, self.panel === panel, panel.isVisible else {
                return
            }
            panel.makeKey()
        }
    }

    private func resizeVisiblePanelIfNeeded() {
        guard let panel = self.panel, panel.isVisible else {
            return
        }

        let screenGeometry: NativeMenuScreenGeometry
        if let screen = panel.screen ?? NSScreen.main {
            screenGeometry = NativeMenuScreenGeometry(frame: screen.frame, visibleFrame: screen.visibleFrame)
        } else if let fallback = self.lastAnchorScreen {
            screenGeometry = fallback
        } else {
            return
        }

        let contentHeight = self.measurePanelContentHeight()
        let layout = NativeMenuPanelLayout.resizedFrame(
            currentFrame: panel.frame,
            contentHeight: contentHeight,
            screen: screenGeometry
        )
        self.isContentScrollable = layout.isScrollable
        if panel.frame != layout.frame {
            panel.setFrame(layout.frame, display: true)
            panel.invalidateShadow()
        }
    }

    private func measurePanelContentHeight() -> CGFloat {
        let controller = NSHostingController(rootView: NativeMenuPanelContentView(controller: self))
        let size = controller.sizeThatFits(in: CGSize(
            width: NativeMenuPanelMetrics.width,
            height: .greatestFiniteMagnitude
        ))
        return ceil(size.height)
    }

    private func currentStatusButtonScreenRect() -> NSRect? {
        guard let button = self.statusItem?.button, let window = button.window else {
            return nil
        }
        let rectInWindow = button.convert(button.bounds, to: nil)
        return window.convertToScreen(rectInWindow)
    }

    private func installDismissMonitors() {
        self.removeDismissMonitors()

        self.globalMouseMonitor = NSEvent.addGlobalMonitorForEvents(
            matching: [.leftMouseDown, .rightMouseDown, .otherMouseDown]
        ) { [weak self] _ in
            MainActor.assumeIsolated {
                self?.handleOutsidePointerEvent(screenPoint: NSEvent.mouseLocation, eventWindowNumber: nil)
            }
        }

        self.localMouseMonitor = NSEvent.addLocalMonitorForEvents(
            matching: [.leftMouseDown, .rightMouseDown, .otherMouseDown]
        ) { [weak self] event in
            let eventWindowNumber = event.windowNumber
            MainActor.assumeIsolated {
                guard let self, let panel = self.panel, panel.isVisible else {
                    return
                }
                if eventWindowNumber == panel.windowNumber {
                    return
                }
                self.handleOutsidePointerEvent(
                    screenPoint: NSEvent.mouseLocation,
                    eventWindowNumber: eventWindowNumber
                )
            }
            return event
        }

        self.localKeyMonitor = NSEvent.addLocalMonitorForEvents(matching: [.keyDown]) { [weak self] event in
            let isEscape = event.keyCode == 53
            let handled = MainActor.assumeIsolated { () -> Bool in
                guard let self, self.isPanelVisible, isEscape else {
                    return false
                }
                self.closePanel()
                return true
            }
            return handled ? nil : event
        }

        let workspaceCenter = NSWorkspace.shared.notificationCenter
        self.workspaceObservers = [
            workspaceCenter.addObserver(
                forName: NSWorkspace.activeSpaceDidChangeNotification,
                object: nil,
                queue: .main
            ) { [weak self] _ in
                MainActor.assumeIsolated {
                    self?.closePanel()
                }
            },
            workspaceCenter.addObserver(
                forName: NSWorkspace.didActivateApplicationNotification,
                object: nil,
                queue: .main
            ) { [weak self] _ in
                MainActor.assumeIsolated {
                    self?.closePanel()
                }
            },
        ]

        let appCenter = NotificationCenter.default
        self.appObservers = [
            appCenter.addObserver(
                forName: NSApplication.didChangeScreenParametersNotification,
                object: nil,
                queue: .main
            ) { [weak self] _ in
                MainActor.assumeIsolated {
                    self?.closePanel()
                }
            },
            appCenter.addObserver(
                forName: NSWindow.didBecomeKeyNotification,
                object: nil,
                queue: .main
            ) { [weak self] notification in
                MainActor.assumeIsolated {
                    guard let self, let panel = self.panel, panel.isVisible else {
                        return
                    }
                    if let keyWindow = notification.object as? NSWindow, keyWindow !== panel {
                        self.closePanel()
                    }
                }
            },
        ]
    }

    private func removeDismissMonitors() {
        if let monitor = self.globalMouseMonitor {
            NSEvent.removeMonitor(monitor)
            self.globalMouseMonitor = nil
        }
        if let monitor = self.localMouseMonitor {
            NSEvent.removeMonitor(monitor)
            self.localMouseMonitor = nil
        }
        if let monitor = self.localKeyMonitor {
            NSEvent.removeMonitor(monitor)
            self.localKeyMonitor = nil
        }

        let workspaceCenter = NSWorkspace.shared.notificationCenter
        for observer in self.workspaceObservers {
            workspaceCenter.removeObserver(observer)
        }
        self.workspaceObservers.removeAll()

        let appCenter = NotificationCenter.default
        for observer in self.appObservers {
            appCenter.removeObserver(observer)
        }
        self.appObservers.removeAll()
    }

    private func handleOutsidePointerEvent(screenPoint: NSPoint, eventWindowNumber: Int?) {
        guard let panel = self.panel, panel.isVisible else {
            return
        }
        if panel.frame.contains(screenPoint) {
            return
        }

        let statusWindowNumber = self.statusItem?.button?.window?.windowNumber
        let clickedStatusButton = (eventWindowNumber != nil && eventWindowNumber == statusWindowNumber)
            || NativeMenuPanelLayout.isPoint(screenPoint, insideStatusButtonRect: self.currentStatusButtonScreenRect())
            || NativeMenuPanelLayout.isPoint(screenPoint, insideStatusButtonRect: self.lastAnchorScreenRect)

        if clickedStatusButton {
            self.markStatusItemDismissal()
        }
        self.closePanel()
    }

    private func clearStatusItemHighlight() {
        guard let button = self.statusItem?.button else {
            return
        }
        button.highlight(false)
        button.needsDisplay = true
        button.displayIfNeeded()
    }

    private func clearStatusItemHighlightSoon() {
        self.clearStatusItemHighlight()
        DispatchQueue.main.async { [weak self] in
            self?.clearStatusItemHighlight()
        }
    }

    private func beginRefresh(platformId: String, accountId: String?) {
        self.clearRefreshTask?.cancel()
        self.refreshStartedAt = Date()
        self.refreshingPlatformId = platformId
        self.refreshingAccountId = accountId
    }

    private func finishRefreshIfNeeded() {
        guard let refreshingPlatformId else {
            return
        }
        let refreshingAccountId = self.refreshingAccountId
        let elapsed = Date().timeIntervalSince(self.refreshStartedAt ?? .distantPast)
        let remainingDelay = max(0, 0.45 - elapsed)

        self.clearRefreshTask?.cancel()
        self.clearRefreshTask = Task { [weak self] in
            if remainingDelay > 0 {
                try? await Task.sleep(nanoseconds: UInt64(remainingDelay * 1_000_000_000))
            }
            guard !Task.isCancelled else {
                return
            }
            await MainActor.run {
                guard let self,
                      self.refreshingPlatformId == refreshingPlatformId,
                      self.refreshingAccountId == refreshingAccountId
                else {
                    return
                }
                self.refreshingPlatformId = nil
                self.refreshingAccountId = nil
                self.refreshStartedAt = nil
                self.resizeVisiblePanelIfNeeded()
            }
        }
    }
}

enum NativeRustAction {
    case refresh
    case switchAccount
    case openDetails
    case viewAllAccounts
    case openCockpitTools
    case settings
    case quit
}
