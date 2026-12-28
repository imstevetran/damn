#if os(iOS)
import UIKit
import PhotosUI
import UniformTypeIdentifiers

/// files.pick on iOS: Photos for pictures (no permission needed, and HEIC
/// photos come as JPEG), the Files picker for anything else, or the camera.
/// `done` gets each file as name, type and bytes; nothing when cancelled.
/// Used by the Flutter plugin and the SwiftUI host alike.
final class ElysiumPicker: NSObject, UIDocumentPickerDelegate, PHPickerViewControllerDelegate, UIImagePickerControllerDelegate, UINavigationControllerDelegate {
  /// The picker showing, kept while it's up (its delegate is weak).
  static var showing: ElysiumPicker?
  private let done: ([(name: String, type: String, bytes: Data)]) -> Void

  private init(done: @escaping ([(name: String, type: String, bytes: Data)]) -> Void) {
    self.done = done
  }

  /// The screen in front, to show the picker over.
  static func top() -> UIViewController? {
    let scene = UIApplication.shared.connectedScenes.compactMap { $0 as? UIWindowScene }.first
    guard var top = scene?.windows.first(where: { $0.isKeyWindow })?.rootViewController ?? scene?.windows.first?.rootViewController else { return nil }
    while let shown = top.presentedViewController { top = shown }
    return top
  }

  static func pick(accept: [String], multiple: Bool, camera: String, done: @escaping ([(name: String, type: String, bytes: Data)]) -> Void) {
    guard let top = top() else { return done([]) }
    let p = ElysiumPicker(done: done)
    showing = p
    if !camera.isEmpty {
      guard UIImagePickerController.isSourceTypeAvailable(.camera) else { return p.finish([]) }
      let c = UIImagePickerController()
      c.sourceType = .camera
      if camera == "front", UIImagePickerController.isCameraDeviceAvailable(.front) { c.cameraDevice = .front }
      c.delegate = p
      top.present(c, animated: true)
      return
    }
    let wanted = accept.map { $0.trimmingCharacters(in: .whitespaces).lowercased() }
    if !wanted.isEmpty && wanted.allSatisfy({ $0.hasPrefix("image/") }) {
      var config = PHPickerConfiguration()
      config.filter = .images
      config.selectionLimit = multiple ? 0 : 1
      let ph = PHPickerViewController(configuration: config)
      ph.delegate = p
      top.present(ph, animated: true)
      return
    }
    let types: [UTType] = wanted.compactMap { t in
      if t.hasPrefix(".") { return UTType(filenameExtension: String(t.dropFirst())) }
      switch t {
      case "image/*": return .image
      case "video/*": return .movie
      case "audio/*": return .audio
      case "text/*": return .text
      default: return UTType(mimeType: t)
      }
    }
    let doc = UIDocumentPickerViewController(forOpeningContentTypes: types.isEmpty ? [.item] : types, asCopy: true)
    doc.allowsMultipleSelection = multiple
    doc.delegate = p
    top.present(doc, animated: true)
  }

  private func finish(_ files: [(name: String, type: String, bytes: Data)]) {
    ElysiumPicker.showing = nil
    DispatchQueue.main.async { self.done(files) }
  }

  static func typeOf(_ name: String) -> String {
    UTType(filenameExtension: (name as NSString).pathExtension)?.preferredMIMEType ?? "application/octet-stream"
  }

  func documentPicker(_ controller: UIDocumentPickerViewController, didPickDocumentsAt urls: [URL]) {
    finish(urls.compactMap { u in
      guard let d = try? Data(contentsOf: u) else { return nil }
      return (u.lastPathComponent, ElysiumPicker.typeOf(u.lastPathComponent), d)
    })
  }

  func documentPickerWasCancelled(_ controller: UIDocumentPickerViewController) {
    finish([])
  }

  func picker(_ picker: PHPickerViewController, didFinishPicking results: [PHPickerResult]) {
    picker.dismiss(animated: true)
    if results.isEmpty { return finish([]) }
    var got = [(name: String, type: String, bytes: Data)?](repeating: nil, count: results.count)
    let lock = NSLock()
    let group = DispatchGroup()
    for (i, r) in results.enumerated() {
      group.enter()
      let stem = r.itemProvider.suggestedName ?? "photo-\(i + 1)"
      r.itemProvider.loadDataRepresentation(forTypeIdentifier: UTType.jpeg.identifier) { data, _ in
        if let d = data {
          lock.lock()
          got[i] = (stem + ".jpg", "image/jpeg", d)
          lock.unlock()
        }
        group.leave()
      }
    }
    group.notify(queue: .main) { self.finish(got.compactMap { $0 }) }
  }

  func imagePickerController(_ picker: UIImagePickerController, didFinishPickingMediaWithInfo info: [UIImagePickerController.InfoKey: Any]) {
    picker.dismiss(animated: true)
    if let image = info[.originalImage] as? UIImage, let d = image.jpegData(compressionQuality: 0.9) {
      finish([("photo.jpg", "image/jpeg", d)])
    } else {
      finish([])
    }
  }

  func imagePickerControllerDidCancel(_ picker: UIImagePickerController) {
    picker.dismiss(animated: true)
    finish([])
  }
}
#endif
