import AVFoundation
#if os(iOS)
import Flutter
import UIKit
#else
import FlutterMacOS
import AppKit
#endif

/// Sound for Damn games: `load` keeps a sound's samples under an id,
/// `play` {id, volume, loop, voice} plays it (`volume` {voice, volume, seconds}
/// moves that one's volume, `stop` {voice} ends it). The Dart side makes the samples (tones and WAV
/// files), so every platform plays the same ones. Also `share` {name,
/// bytes}: the share sheet with that file (iOS), `copyPicture` {bytes}: a
/// PNG on the clipboard, and `pickFiles` {accept, multiple, camera}: Photos,
/// the Files picker or the camera (ElysiumPicker), answered with each file.
public class ElysiumGamePlugin: NSObject, FlutterPlugin {
  private let engine = AVAudioEngine()
  private var clips: [String: AVAudioPCMBuffer] = [:]
  /// What's playing, by its number, and the volumes on the move.
  private var voices: [Int: AVAudioPlayerNode] = [:]
  private var fades: [Int: Timer] = [:]

  public static func register(with registrar: FlutterPluginRegistrar) {
    #if os(iOS)
    let messenger = registrar.messenger()
    #else
    let messenger = registrar.messenger
    #endif
    let channel = FlutterMethodChannel(name: "elysium/game", binaryMessenger: messenger)
    registrar.addMethodCallDelegate(ElysiumGamePlugin(), channel: channel)
  }

  public func handle(_ call: FlutterMethodCall, result: @escaping FlutterResult) {
    let a = call.arguments as? [String: Any] ?? [:]
    switch call.method {
    case "load":
      guard let id = a["id"] as? String, let data = a["samples"] as? FlutterStandardTypedData else {
        result(FlutterError(code: "args", message: "no id or samples", details: nil))
        return
      }
      let rate = (a["rate"] as? NSNumber)?.doubleValue ?? 48000
      let count = data.data.count / 4
      if count > 0, let format = AVAudioFormat(standardFormatWithSampleRate: rate, channels: 1),
         let buffer = AVAudioPCMBuffer(pcmFormat: format, frameCapacity: AVAudioFrameCount(count)) {
        buffer.frameLength = AVAudioFrameCount(count)
        data.data.withUnsafeBytes { raw in
          let floats = raw.bindMemory(to: Float.self)
          buffer.floatChannelData![0].update(from: floats.baseAddress!, count: count)
        }
        clips[id] = buffer
      }
      result(nil)
    case "play":
      if let id = a["id"] as? String, let buffer = clips[id] {
        play(buffer, volume: (a["volume"] as? NSNumber)?.floatValue ?? 1, loop: a["loop"] as? Bool ?? false, voice: (a["voice"] as? NSNumber)?.intValue ?? 0)
      }
      result(nil)
    case "volume":
      if let voice = (a["voice"] as? NSNumber)?.intValue {
        fade(voice, to: (a["volume"] as? NSNumber)?.floatValue ?? 1, seconds: (a["seconds"] as? NSNumber)?.doubleValue ?? 0)
      }
      result(nil)
    case "stop":
      if let voice = (a["voice"] as? NSNumber)?.intValue { end(voice) }
      result(nil)
    case "share":
      #if os(iOS)
      if let name = a["name"] as? String, let data = (a["bytes"] as? FlutterStandardTypedData)?.data {
        let url = FileManager.default.temporaryDirectory.appendingPathComponent(name)
        if (try? data.write(to: url)) != nil {
          let scene = UIApplication.shared.connectedScenes.compactMap { $0 as? UIWindowScene }.first
          if var top = scene?.windows.first(where: { $0.isKeyWindow })?.rootViewController ?? scene?.windows.first?.rootViewController {
            while let shown = top.presentedViewController { top = shown }
            let sheet = UIActivityViewController(activityItems: [url], applicationActivities: nil)
            // On an iPad the sheet points at the middle of the screen.
            sheet.popoverPresentationController?.sourceView = top.view
            sheet.popoverPresentationController?.sourceRect = CGRect(x: top.view.bounds.midX, y: top.view.bounds.midY, width: 0, height: 0)
            sheet.popoverPresentationController?.permittedArrowDirections = []
            top.present(sheet, animated: true)
          }
        }
      }
      #endif
      result(nil)
    case "shareText":
      #if os(iOS)
      if let text = a["text"] as? String {
        // A link is shared as an address (apps show its page), else as text.
        let item: Any = (a["link"] as? Bool ?? false) ? (URL(string: text) as Any? ?? text) : text
        let scene = UIApplication.shared.connectedScenes.compactMap { $0 as? UIWindowScene }.first
        if var top = scene?.windows.first(where: { $0.isKeyWindow })?.rootViewController ?? scene?.windows.first?.rootViewController {
          while let shown = top.presentedViewController { top = shown }
          let sheet = UIActivityViewController(activityItems: [item], applicationActivities: nil)
          if let title = a["title"] as? String { sheet.setValue(title, forKey: "subject") }
          sheet.popoverPresentationController?.sourceView = top.view
          sheet.popoverPresentationController?.sourceRect = CGRect(x: top.view.bounds.midX, y: top.view.bounds.midY, width: 0, height: 0)
          sheet.popoverPresentationController?.permittedArrowDirections = []
          top.present(sheet, animated: true)
        }
      }
      #endif
      result(nil)
    case "pickFiles":
      #if os(iOS)
      ElysiumPicker.pick(accept: a["accept"] as? [String] ?? [], multiple: a["multiple"] as? Bool ?? false, camera: a["camera"] as? String ?? "") { files in
        result(files.map { ["name": $0.name, "type": $0.type, "bytes": FlutterStandardTypedData(bytes: $0.bytes)] })
      }
      #else
      result([])
      #endif
    case "copyPicture":
      guard let data = (a["bytes"] as? FlutterStandardTypedData)?.data else {
        result(false)
        return
      }
      #if os(iOS)
      UIPasteboard.general.setData(data, forPasteboardType: "public.png")
      #else
      NSPasteboard.general.clearContents()
      NSPasteboard.general.setData(data, forType: .png)
      #endif
      result(true)
    default:
      result(FlutterMethodNotImplemented)
    }
  }

  private func play(_ buffer: AVAudioPCMBuffer, volume: Float, loop: Bool, voice: Int) {
    let player = AVAudioPlayerNode()
    engine.attach(player)
    engine.connect(player, to: engine.mainMixerNode, format: buffer.format)
    if !engine.isRunning {
      do { try engine.start() } catch {
        engine.detach(player)
        return
      }
    }
    voices[voice] = player
    player.volume = volume
    player.scheduleBuffer(buffer, at: nil, options: loop ? .loops : []) { [weak self] in
      DispatchQueue.main.async { self?.end(voice) }
    }
    player.play()
  }

  /// Take a voice away (it ended, or was stopped).
  private func end(_ voice: Int) {
    fades.removeValue(forKey: voice)?.invalidate()
    guard let player = voices.removeValue(forKey: voice) else { return }
    player.stop()
    engine.detach(player)
  }

  /// Move a voice's volume in steps of 1/60 s.
  private func fade(_ voice: Int, to: Float, seconds: Double) {
    fades.removeValue(forKey: voice)?.invalidate()
    guard let player = voices[voice] else { return }
    let steps = Int((seconds * 60).rounded(.up))
    if steps < 1 {
      player.volume = to
      return
    }
    let from = player.volume
    var step = 0
    fades[voice] = Timer.scheduledTimer(withTimeInterval: 1.0 / 60, repeats: true) { [weak self] timer in
      step += 1
      player.volume = step >= steps ? to : from + (to - from) * Float(step) / Float(steps)
      if step >= steps {
        timer.invalidate()
        self?.fades.removeValue(forKey: voice)
      }
    }
  }
}
