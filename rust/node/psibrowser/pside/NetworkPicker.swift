import AppKit

// The first window contains native controls only. A page can neither choose
// a network nor grant its Supervisor access to the native AI channel.
@MainActor
private final class NetworkPicker: NSObject, NSComboBoxDelegate {
    private let dialog = NSAlert()
    private let local = NSButton(radioButtonWithTitle: "Local development", target: nil, action: nil)
    private let hosted = NSButton(radioButtonWithTitle: "Verified hosted network", target: nil, action: nil)
    private let address = NSComboBox()
    private let models = NSButton(checkboxWithTitle: "Allow this network to request local AI", target: nil, action: nil)
    private let remember = NSButton(checkboxWithTitle: "Use this choice at startup", target: nil, action: nil)
    private var approved = ""
    private let body = NSView(frame: NSRect(x: 0, y: 0, width: 398, height: 259))
    private func add(_ view: NSView, _ y: Int, indent: Int = 0, height: Int = 22) {
        view.frame = NSRect(x: indent, y: y, width: 398 - indent, height: height)
        body.addSubview(view)
    }
    private func note(_ text: String, _ y: Int) {
        let label = NSTextField(wrappingLabelWithString: text)
        label.font = .systemFont(ofSize: 12)
        label.textColor = .secondaryLabelColor
        add(label, y, indent: 20, height: 34)
    }
    @objc private func selectMode(_ sender: NSButton) {
        local.state = sender === local ? .on : .off
        hosted.state = sender === hosted ? .on : .off
        sync()
        if hosted.state == .on { dialog.window.makeFirstResponder(address) }
    }
    private func sync() {
        let remote = hosted.state == .on
        address.isEnabled = remote
        models.isEnabled = remote
        if !remote || address.stringValue != approved { models.state = .off }
        dialog.buttons.first?.isEnabled = !remote || !address.stringValue.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty
    }
    func controlTextDidChange(_ obj: Notification) { sync() }
    func comboBoxSelectionDidChange(_ notification: Notification) {
        models.state = .off
        dialog.buttons.first?.isEnabled = address.indexOfSelectedItem >= 0
    }
    func choose(_ config: [String: Any]) -> String? {
        let restart = config["restart"] as? Bool == true
        dialog.messageText = "Choose a network"
        dialog.informativeText = (config["error"] as? String) ??
            (restart ? "PsiDE will reopen with the selected network. Each network keeps its own sign-in and storage." :
                       "Each network keeps its own sign-in and storage. Change networks later with ⌘,")
        dialog.addButton(withTitle: restart ? "Restart PsiDE" : "Open")
        dialog.addButton(withTitle: "Cancel").keyEquivalent = "\u{1b}"
        for radio in [local, hosted] {
            radio.font = .systemFont(ofSize: 14, weight: .semibold)
            radio.target = self
            radio.action = #selector(selectMode(_:))
        }
        add(local, 235)
        note("Open the editor and start a private node on this Mac.", 200)
        add(hosted, 176)
        note("Verify app files before opening Home. Requires a trusted deployment checkpoint and a live independent observer.", 140)
        address.placeholderString = "Network domain or HTTPS address"
        address.completes = false
        let bundled = (Bundle.main.urls(forResourcesWithExtension: "json", subdirectory: "verified") ?? [])
            .map { $0.deletingPathExtension().lastPathComponent.replacingOccurrences(of: "_", with: ":") }
            .sorted()
        let recent = config["recent"] as? [String] ?? []
        address.addItems(withObjectValues: recent + bundled.filter { !recent.contains($0) })
        address.stringValue = config["endpoint"] as? String ?? bundled.first ?? ""
        address.delegate = self
        add(address, 106, indent: 20, height: 28)
        add(models, 80, indent: 20)
        note("Only enable this for a network you trust. This Mac asks before model use or access to a local server.", 45)
        add(remember, 5)
        let remote = config["mode"] as? String == "hosted" || (config["mode"] == nil && bundled.count == 1)
        local.state = remote ? .off : .on
        hosted.state = remote ? .on : .off
        if config["ai"] as? Bool == true {
            approved = address.stringValue
            models.state = .on
        }
        remember.state = config["auto"] as? Bool == true ? .on : .off
        dialog.accessoryView = body
        sync()
        if remote { dialog.window.initialFirstResponder = address }
        NSApplication.shared.activate(ignoringOtherApps: true)
        guard dialog.runModal() == .alertFirstButtonReturn else { return nil }
        let result: [String: Any] = [
            "mode": hosted.state == .on ? "hosted" : "local",
            "endpoint": address.stringValue, "ai": models.state == .on,
            "auto": remember.state == .on
        ]
        guard let output = try? JSONSerialization.data(withJSONObject: result) else { return nil }
        return String(data: output, encoding: .utf8)
    }
}

@_cdecl("pside_pick_network")
@MainActor public func pickNetwork(_ input: UnsafePointer<CChar>) -> UnsafeMutablePointer<CChar>? {
    let picker = NetworkPicker()
    defer { withExtendedLifetime(picker) {} }
    guard let settings = try? JSONSerialization.jsonObject(with: Data(String(cString: input).utf8)) as? [String: Any],
          let result = picker.choose(settings) else { return nil }
    return strdup(result)
}
