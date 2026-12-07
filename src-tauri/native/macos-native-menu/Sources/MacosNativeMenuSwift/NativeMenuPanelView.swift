import AppKit
import SwiftUI

struct NativeMenuPanelRootView: View {
    @ObservedObject var controller: NativeMenuPopoverController

    var body: some View {
        Group {
            if self.controller.isContentScrollable {
                ScrollView(.vertical, showsIndicators: true) {
                    NativeMenuPanelContentView(controller: self.controller)
                }
            } else {
                NativeMenuPanelContentView(controller: self.controller)
            }
        }
        .frame(width: NativeMenuPanelMetrics.width, alignment: .topLeading)
        .overlay(
            RoundedRectangle(
                cornerRadius: NativeMenuPanelMetrics.cornerRadius,
                style: .continuous
            )
            .strokeBorder(Color(nsColor: .separatorColor).opacity(0.42), lineWidth: 0.5)
            .allowsHitTesting(false)
        )
    }
}

struct NativeMenuPanelContentView: View {
    @ObservedObject var controller: NativeMenuPopoverController

    var body: some View {
        Group {
            if let snapshot = self.controller.snapshot {
                VStack(alignment: .leading, spacing: 0) {
                    if !snapshot.platforms.isEmpty {
                        NativeMenuSwitcherSectionView(
                            controller: self.controller,
                            snapshot: snapshot
                        )
                    }

                    if let platform = self.controller.selectedPlatform {
                        if !snapshot.platforms.isEmpty {
                            NativeMenuSectionDivider()
                        }

                        NativeMenuAccountSectionView(
                            controller: self.controller,
                            platform: platform,
                            strings: snapshot.strings
                        )

                        NativeMenuSectionDivider()

                        VStack(alignment: .leading, spacing: 2) {
                            NativeMenuActionRow(
                                title: snapshot.strings.open_details,
                                systemName: "arrow.up.forward.app",
                                action: { self.controller.dispatch(action: .openDetails) }
                            )
                            NativeMenuActionRow(
                                title: snapshot.strings.view_all_accounts,
                                systemName: "person.2",
                                action: { self.controller.dispatch(action: .viewAllAccounts) }
                            )
                        }
                        .padding(.horizontal, 6)
                        .padding(.vertical, 4)
                    }

                    if !snapshot.platforms.isEmpty || self.controller.selectedPlatform != nil {
                        NativeMenuSectionDivider()
                    }

                    VStack(alignment: .leading, spacing: 2) {
                        NativeMenuActionRow(
                            title: snapshot.strings.open_cockpit_tools,
                            systemName: "macwindow",
                            action: { self.controller.dispatch(action: .openCockpitTools) }
                        )
                        NativeMenuActionRow(
                            title: snapshot.strings.settings,
                            systemName: "gearshape",
                            action: { self.controller.dispatch(action: .settings) }
                        )
                        NativeMenuActionRow(
                            title: snapshot.strings.quit,
                            systemName: "power",
                            action: { self.controller.dispatch(action: .quit) }
                        )
                    }
                    .padding(.horizontal, 6)
                    .padding(.top, 4)
                    .padding(.bottom, 6)
                }
                .padding(.top, 4)
            }
        }
        .frame(width: NativeMenuPanelMetrics.width, alignment: .topLeading)
    }
}

private struct NativeMenuSectionDivider: View {
    var body: some View {
        Divider()
            .overlay(Color(nsColor: .separatorColor).opacity(0.45))
            .padding(.horizontal, 12)
            .padding(.vertical, 2)
    }
}

private struct NativeMenuActionRow: View {
    let title: String
    let systemName: String
    let action: () -> Void
    @State private var hovering = false

    var body: some View {
        Button(action: self.action) {
            HStack(spacing: 8) {
                Image(systemName: self.systemName)
                    .font(.system(size: 13, weight: .regular))
                    .foregroundColor(self.foregroundColor)
                    .frame(width: 18, height: 18)

                Text(self.title)
                    .font(.system(size: 13))
                    .foregroundColor(self.foregroundColor)
                    .lineLimit(1)
                    .truncationMode(.tail)

                Spacer(minLength: 0)
            }
            .padding(.horizontal, 10)
            .padding(.vertical, 5)
            .background(
                RoundedRectangle(cornerRadius: 6, style: .continuous)
                    .fill(self.hovering ? Color(nsColor: .selectedContentBackgroundColor) : Color.clear)
            )
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .onHover { inside in
            self.hovering = inside
        }
    }

    private var foregroundColor: Color {
        self.hovering ? .white : Color(nsColor: .labelColor)
    }
}
