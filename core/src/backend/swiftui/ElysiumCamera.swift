// The `camera` module's host, and the file a camera and a microphone are
// recorded to together.
#if os(macOS)
import AppKit
import AVFoundation
import SwiftUI

/// The camera's picture, live (mirrored unless told otherwise; the file never is).
struct CameraBox: NSViewRepresentable {
    let camera: Int
    let mirrored: Bool
    let fit: String?

    final class Pane: NSView {
        let picture = AVCaptureVideoPreviewLayer()
        var camera = -1
        var mirrored = true
        var watch: NSObjectProtocol?
        override init(frame: NSRect) {
            super.init(frame: frame)
            wantsLayer = true
            layer = CALayer()
            layer?.backgroundColor = NSColor.black.cgColor
            layer?.addSublayer(picture)
            watch = NotificationCenter.default.addObserver(forName: ElysiumCamera.opened, object: nil, queue: .main) { [weak self] _ in
                MainActor.assumeIsolated { self?.connect() }
            }
        }
        required init?(coder: NSCoder) { nil }
        func connect() {
            let s = ElysiumRecorders.shared.camera(camera)?.session
            if picture.session !== s { picture.session = s }
            if let c = picture.connection, c.isVideoMirroringSupported {
                c.automaticallyAdjustsVideoMirroring = false
                c.isVideoMirrored = mirrored
            }
        }
        override func layout() {
            super.layout()
            CATransaction.begin()
            CATransaction.setDisableActions(true)
            picture.frame = bounds
            CATransaction.commit()
        }
    }

    func makeNSView(context: Context) -> Pane { Pane(frame: .zero) }
    func updateNSView(_ v: Pane, context: Context) {
        v.camera = camera
        v.mirrored = mirrored
        v.picture.videoGravity = fit == "cover" ? .resizeAspectFill : fit == "fill" ? .resize : .resizeAspect
        v.connect()
    }
    static func dismantleNSView(_ v: Pane, coordinator: ()) {
        if let w = v.watch { NotificationCenter.default.removeObserver(w) }
        v.picture.session = nil
    }
}

/// One open camera and its microphone, on one session: both are timed by the
/// session's clock. Everything but its start is on its own queue.
final class ElysiumCamera: NSObject, ElysiumRecorder, AVCaptureVideoDataOutputSampleBufferDelegate, AVCaptureAudioDataOutputSampleBufferDelegate, @unchecked Sendable {
    static let opened = Notification.Name("ElysiumCameraOpened")
    /// ELYSIUM_CAMERA=test: a picture that flashes with a beep each second in
    /// place of a camera and a microphone, for tests; the full path of a movie
    /// gives that movie's picture, again and again, with the same beep.
    static let pretending = ProcessInfo.processInfo.environment["ELYSIUM_CAMERA"] ?? ""
    static let pretend = pretending == "test" || pretending.hasPrefix("/")

    let session = AVCaptureSession()
    private let queue = DispatchQueue(label: "camera", qos: .userInitiated)
    private let device: String?
    private let microphone: String?
    private let silent: Bool
    private let size: String?
    private let fps: Double?
    private let say: @Sendable ([String: Any], Bool) -> Void
    private let picture = AVCaptureVideoDataOutput()
    private let sound = AVCaptureAudioDataOutput()
    private var watching: [NSObjectProtocol] = []
    private var clock: DispatchSourceTimer?
    private var closed = false
    private var seen = Date()
    private var heard = Date()
    private var settings: [String: Any] = [:]
    private var film: ElysiumFilm?
    private let unseen: Bool
    private var watcher: ElysiumWatcher?
    private var isReady = false
    private var peak: Float = 0
    private var lastLevel = Date.distantPast

    init(_ a: [String: Any], say: @escaping @Sendable ([String: Any], Bool) -> Void) {
        device = a["device"] as? String
        microphone = a["microphone"] as? String
        silent = (a["microphone"] as? Bool) == false && a["microphone"] as? String == nil
        size = a["size"] as? String
        fps = (a["fps"] as? NSNumber)?.doubleValue
        unseen = a["picture"] as? Bool == false
        self.say = say
        if a["track"] is [String: Any] || a["track"] as? Bool == true { watcher = ElysiumWatcher(ElysiumLooks(a["track"])) { say($0, false) } }
    }

    static func devices() -> [AVCaptureDevice] {
        AVCaptureDevice.DiscoverySession(deviceTypes: [.builtInWideAngleCamera, .external, .continuityCamera, .deskViewCamera], mediaType: .video, position: .unspecified).devices
    }

    /// 1 for a 16:9 picture, which comes before a larger one of another
    /// shape (a Mac's camera gives a square for its own effects).
    private static func wide(_ w: Int, _ h: Int) -> Int { abs(Double(w) / Double(max(1, h)) - 16 / 9) < 0.02 ? 1 : 0 }

    /// What a camera can give, best first.
    static func sizes(_ d: AVCaptureDevice) -> [[String: Any]] {
        var best: [String: (Int, Int, Double)] = [:]
        for f in d.formats {
            let s = CMVideoFormatDescriptionGetDimensions(f.formatDescription)
            let most = f.videoSupportedFrameRateRanges.map(\.maxFrameRate).max() ?? 0
            let key = "\(s.width)x\(s.height)"
            if most > best[key]?.2 ?? 0 { best[key] = (Int(s.width), Int(s.height), most) }
        }
        return best.values.sorted { (wide($0.0, $0.1), $0.0 * $0.1, $0.2) > (wide($1.0, $1.1), $1.0 * $1.1, $1.2) }.map { ["width": $0.0, "height": $0.1, "fps": $0.2.rounded()] }
    }

    func start() {
        ElysiumRecorders.permission(.video) { ok in
            let next: @Sendable (Bool) -> Void = { heardOk in
                self.queue.async {
                    guard !self.closed else { return }
                    if !ok { return self.fail("the camera is refused: System Settings, Privacy & Security, Camera") }
                    if !heardOk { return self.fail("the microphone is refused: System Settings, Privacy & Security, Microphone") }
                    self.seen = Date()
                    self.heard = Date()
                    if Self.pretend { self.startTest() } else { self.startSession() }
                }
            }
            if !ok || self.silent { next(true) } else { ElysiumRecorders.permission(.audio, next) }
        }
    }

    private func startSession() {
        guard let cam = device == nil ? AVCaptureDevice.default(for: .video) : AVCaptureDevice(uniqueID: device!) else {
            return fail(device == nil ? "there's no camera" : "that camera isn't plugged in")
        }
        let mic = silent ? nil : microphone == nil ? AVCaptureDevice.default(for: .audio) : AVCaptureDevice(uniqueID: microphone!)
        if !silent && mic == nil { return fail(microphone == nil ? "there's no microphone" : "that microphone isn't plugged in") }
        // The best format: the size asked for, or the largest; then the rate.
        let limit = fps ?? 60
        func most(_ f: AVCaptureDevice.Format) -> Double { f.videoSupportedFrameRateRanges.map { min($0.maxFrameRate, limit) }.max() ?? 0 }
        func area(_ f: AVCaptureDevice.Format) -> Int { let s = CMVideoFormatDescriptionGetDimensions(f.formatDescription); return Int(s.width) * Int(s.height) }
        let fitting = cam.formats.filter { f in
            let s = CMVideoFormatDescriptionGetDimensions(f.formatDescription)
            return (size == nil || size == "\(s.width)x\(s.height)")
                && (fps == nil || f.videoSupportedFrameRateRanges.contains { $0.minFrameRate - 0.1 <= limit && $0.maxFrameRate + 0.1 >= limit })
        }
        func shape(_ f: AVCaptureDevice.Format) -> Int { let s = CMVideoFormatDescriptionGetDimensions(f.formatDescription); return Self.wide(Int(s.width), Int(s.height)) }
        guard let format = fitting.max(by: { (shape($0), area($0), most($0)) < (shape($1), area($1), most($1)) }) else {
            return fail("\(cam.localizedName) can't give \(size ?? "a picture")\(fps.map { " at \($0) frames a second" } ?? ""): camera.devices lists its sizes")
        }
        let dims = CMVideoFormatDescriptionGetDimensions(format.formatDescription)
        session.beginConfiguration()
        do {
            let input = try AVCaptureDeviceInput(device: cam)
            guard session.canAddInput(input), session.canAddOutput(picture) else { session.commitConfiguration(); return fail("\(cam.localizedName) can't be used") }
            session.addInput(input)
            session.addOutput(picture)
            if let mic {
                let input = try AVCaptureDeviceInput(device: mic)
                guard session.canAddInput(input), session.canAddOutput(sound) else { session.commitConfiguration(); return fail("\(mic.localizedName) can't be used") }
                session.addInput(input)
                session.addOutput(sound)
                sound.audioSettings = [
                    AVFormatIDKey: kAudioFormatLinearPCM, AVSampleRateKey: ElysiumMicrophone.rate, AVLinearPCMBitDepthKey: 32,
                    AVLinearPCMIsFloatKey: true, AVLinearPCMIsBigEndianKey: false, AVLinearPCMIsNonInterleaved: false,
                ]
                sound.setSampleBufferDelegate(self, queue: queue)
            }
        } catch {
            session.commitConfiguration()
            return fail(error.localizedDescription)
        }
        picture.alwaysDiscardsLateVideoFrames = false
        picture.videoSettings = [
            kCVPixelBufferPixelFormatTypeKey as String: kCVPixelFormatType_420YpCbCr8BiPlanarVideoRange,
            kCVPixelBufferWidthKey as String: dims.width, kCVPixelBufferHeightKey as String: dims.height,
        ]
        picture.setSampleBufferDelegate(self, queue: queue)
        if let c = picture.connection(with: .video), c.isVideoMirroringSupported {
            c.automaticallyAdjustsVideoMirroring = false
            c.isVideoMirrored = false
        }
        session.commitConfiguration()
        // (The device stays locked until the session runs, or the session
        // would choose a format of its own.)
        let rate = most(format)
        do {
            try cam.lockForConfiguration()
            cam.activeFormat = format
            if let r = format.videoSupportedFrameRateRanges.first(where: { $0.maxFrameRate + 0.1 >= rate && $0.minFrameRate - 0.1 <= rate }) {
                let one = abs(r.maxFrameRate - rate) < 0.1 ? r.minFrameDuration : CMTime(value: 1000, timescale: CMTimeScale(rate * 1000))
                cam.activeVideoMinFrameDuration = one
                cam.activeVideoMaxFrameDuration = one
            }
            session.startRunning()
            cam.unlockForConfiguration()
        } catch {
            return fail("\(cam.localizedName) is in use: \(error.localizedDescription)")
        }
        let hevc = picture.availableVideoCodecTypesForAssetWriter(writingTo: .mov).contains(.hevc)
        settings = picture.recommendedVideoSettings(forVideoCodecType: hevc ? .hevc : .h264, assetWriterOutputFileType: .mov).map { Self.whole($0, Int(dims.width), Int(dims.height)) } ?? Self.plain(Int(dims.width), Int(dims.height))
        let center = NotificationCenter.default
        for (d, what) in [(cam as AVCaptureDevice?, "camera"), (mic, "microphone")] {
            guard let d else { continue }
            watching.append(center.addObserver(forName: AVCaptureDevice.wasDisconnectedNotification, object: d, queue: nil) { [weak self] _ in
                self?.queue.async { self?.fail("the \(what) was unplugged") }
            })
        }
        watching.append(center.addObserver(forName: AVCaptureSession.runtimeErrorNotification, object: session, queue: nil) { [weak self] n in
            let why = (n.userInfo?[AVCaptureSessionErrorKey] as? Error)?.localizedDescription ?? "the camera stopped"
            self?.queue.async { self?.fail(why) }
        })
        let t = DispatchSource.makeTimerSource(queue: queue)
        t.schedule(deadline: .now() + 1, repeating: 1)
        t.setEventHandler { [weak self] in
            guard let self else { return }
            if Date().timeIntervalSince(self.seen) > 5 { return self.fail("no picture comes from the camera") }
            if !self.silent && Date().timeIntervalSince(self.heard) > 5 { self.fail("no sound comes from the microphone") }
        }
        t.resume()
        clock = t
        ready(Int(dims.width), Int(dims.height), rate, cam.localizedName, mic?.localizedName)
    }

    private func ready(_ w: Int, _ h: Int, _ fps: Double, _ cam: String, _ mic: String?) {
        NotificationCenter.default.post(name: Self.opened, object: nil)
        let tell: @Sendable () -> Void = { [self] in
            guard !closed else { return }
            isReady = true
            say(["kind": "ready", "width": w, "height": h, "fps": fps, "camera": cam, "microphone": mic ?? NSNull()] as [String: Any], false)
        }
        if let watcher { watcher.warm { self.queue.async(execute: tell) } } else { tell() }
    }

    /// The system's settings, with the codec and the size it may leave out
    /// (some cameras' do): a file made without them ends the app.
    static func whole(_ s: [String: Any], _ w: Int, _ h: Int) -> [String: Any] {
        s.merging(s[AVVideoCodecKey] == nil ? plain(w, h) : [AVVideoWidthKey: w, AVVideoHeightKey: h]) { _, ours in ours }
    }

    static func plain(_ w: Int, _ h: Int) -> [String: Any] {
        [AVVideoCodecKey: AVVideoCodecType.h264, AVVideoWidthKey: w, AVVideoHeightKey: h]
    }

    /// Now, on the clock the samples are timed by.
    private var now: CMTime { CMClockGetTime(Self.pretend ? CMClockGetHostTimeClock() : session.synchronizationClock ?? CMClockGetHostTimeClock()) }

    func captureOutput(_ output: AVCaptureOutput, didOutput buffer: CMSampleBuffer, from connection: AVCaptureConnection) {
        guard !closed else { return }
        if output === picture { saw(buffer) } else if let s = ElysiumSound(buffer) { hear(s) }
    }

    func captureOutput(_ output: AVCaptureOutput, didDrop buffer: CMSampleBuffer, from connection: AVCaptureConnection) {
        if output === picture { film?.lost(CMSampleBufferGetPresentationTimeStamp(buffer)) }
    }

    private func saw(_ b: CMSampleBuffer) {
        seen = Date()
        film?.see(b)
        if isReady { watcher?.see(b, at: film?.place(CMSampleBufferGetPresentationTimeStamp(b))) }
        if silent { level() }
    }

    private func hear(_ s: ElysiumSound) {
        heard = Date()
        for v in s.samples { peak = max(peak, abs(v)) }
        film?.hear(s)
        level()
    }

    private func level() {
        if let why = film?.problem { return fail(why) }
        guard Date().timeIntervalSince(lastLevel) >= 0.045 else { return }
        lastLevel = Date()
        say(["kind": "level", "level": Double(min(1, peak)), "clipped": peak >= 0.999, "seconds": film?.seconds(at: now) ?? 0, "recording": film?.running ?? false, "dropped": film?.dropped ?? 0], false)
        peak = 0
    }

    func record(_ path: String) {
        queue.async {
            guard !self.closed else { return }
            let refuse = { (why: String) in self.say(["kind": "failed", "why": why, "path": NSNull(), "seconds": 0], false) }
            if self.film != nil { return refuse("it's recording already: stop it first") }
            if !self.isReady { return refuse("the camera isn't ready yet: wait for its \"ready\" event") }
            // (From now, not from when the file is made: what comes meanwhile waits.)
            let from = self.now
            do {
                if self.unseen && self.silent { return refuse("there's nothing to record: \"picture\" and \"microphone\" are both false") }
                let film = try ElysiumFilm(path, picture: self.unseen ? nil : self.settings, sound: !self.silent)
                try self.watcher?.save(to: (path as NSString).deletingPathExtension + ".jsonl")
                film.go(at: from)
                self.film = film
            } catch {
                refuse((error as? ElysiumWav.Problem)?.why ?? error.localizedDescription)
            }
        }
    }

    func pause(_ on: Bool) { queue.async { if on { self.film?.halt(at: self.now) } else { self.film?.go(at: self.now) } } }

    func stop() {
        queue.async {
            guard let f = self.film else { return }
            f.halt(at: self.now)
            // What was seen and heard until now is still on its way.
            self.queue.asyncAfter(deadline: .now() + 0.3) {
                guard self.film === f else { return }
                self.finish()
            }
        }
    }

    private func finish() {
        guard let f = film else { return }
        film = nil
        let end = f.finish(), tracked = watcher?.finish(), why = end ?? tracked?.why
        say(["kind": why == nil ? "saved" : "failed", "why": why ?? NSNull(), "path": f.path, "seconds": f.length, "dropped": f.dropped, "tracking": tracked?.path ?? NSNull(), "missed": tracked?.missed ?? 0] as [String: Any], false)
    }

    /// It can't go on: what was recorded is finished, then it's closed.
    private func fail(_ why: String) {
        guard !closed else { return }
        let f = film
        film = nil
        f?.halt(at: now)
        _ = f?.finish()
        _ = watcher?.finish()
        end()
        say(["kind": "failed", "why": why, "path": f?.path ?? NSNull(), "seconds": f?.length ?? 0] as [String: Any], true)
    }

    private func end() {
        closed = true
        clock?.cancel()
        clock = nil
        for w in watching { NotificationCenter.default.removeObserver(w) }
        watching = []
        if session.isRunning { session.stopRunning() }
    }

    func close() { queue.async { self.shut() } }

    func closeNow() { queue.sync { self.shut() } }

    private func shut() {
        guard !closed else { return }
        film?.halt(at: now)
        finish()
        end()
        say(["kind": "closed"], true)
    }

    private func startTest() {
        let movie = Self.pretending.hasPrefix("/") ? ElysiumTestMovie(Self.pretending) : nil
        if Self.pretending.hasPrefix("/") && movie == nil { return fail("ELYSIUM_CAMERA: \(Self.pretending) isn't a movie that can be read") }
        let (w, h) = movie?.size ?? (640, 360)
        settings = Self.plain(w, h)
        let test = ElysiumTestPicture(w, h)
        let began = now
        var frame = 0, tone = 0
        let t = DispatchSource.makeTimerSource(queue: queue)
        t.schedule(deadline: .now(), repeating: 0.01)
        t.setEventHandler { [weak self] in
            guard let self else { return }
            let at = (self.now - began).seconds
            while Double(frame) / 30 <= at {
                if let b = test.frame(began + CMTime(value: CMTimeValue(frame), timescale: 30), flash: frame % 30 < 3, of: movie?.next()) { self.saw(b) }
                frame += 1
            }
            let due = Int(at * 48000)
            if due - tone >= 480 && !self.silent {
                self.hear(ElysiumTestPicture.beep(tone..<due, began))
                tone = due
            }
        }
        t.resume()
        clock = t
        ready(w, h, 30, movie == nil ? "a test picture" : "a test movie", silent ? nil : "a test sound")
    }
}

/// A piece of sound: samples side by side by channel, and when it began.
struct ElysiumSound {
    var samples: [Float]
    let channels: Int
    let at: CMTime
    var frames: Int { samples.count / channels }

    init(samples: [Float], channels: Int, at: CMTime) {
        self.samples = samples
        self.channels = channels
        self.at = at
    }

    init?(_ b: CMSampleBuffer) {
        guard let block = CMSampleBufferGetDataBuffer(b), let kind = CMSampleBufferGetFormatDescription(b),
              let about = CMAudioFormatDescriptionGetStreamBasicDescription(kind) else { return nil }
        var s = [Float](repeating: 0, count: CMBlockBufferGetDataLength(block) / 4)
        let got = s.withUnsafeMutableBytes { CMBlockBufferCopyDataBytes(block, atOffset: 0, dataLength: $0.count, destination: $0.baseAddress!) }
        guard got == kCMBlockBufferNoErr, !s.isEmpty else { return nil }
        self.init(samples: s, channels: max(1, Int(about.pointee.mChannelsPerFrame)), at: CMSampleBufferGetPresentationTimeStamp(b))
    }
}

/// A movie's pictures one after another, from the start again at its end.
final class ElysiumTestMovie {
    private let asset: AVURLAsset
    private let track: AVAssetTrack
    private var reader: AVAssetReader?, out: AVAssetReaderTrackOutput?
    let size: (Int, Int)
    init?(_ path: String) {
        asset = AVURLAsset(url: URL(fileURLWithPath: path))
        guard let t = asset.tracks(withMediaType: .video).first else { return nil }
        track = t
        size = (Int(t.naturalSize.width), Int(t.naturalSize.height))
    }
    func next() -> CVPixelBuffer? {
        for _ in 0..<2 {
            if let b = out?.copyNextSampleBuffer(), let p = CMSampleBufferGetImageBuffer(b) { return p }
            let o = AVAssetReaderTrackOutput(track: track, outputSettings: [kCVPixelBufferPixelFormatTypeKey as String: kCVPixelFormatType_420YpCbCr8BiPlanarVideoRange])
            reader = try? AVAssetReader(asset: asset)
            reader?.add(o)
            reader?.startReading()
            out = o
        }
        return nil
    }
}

/// A picture and a sound for tests: white with a beep, a tenth of each second.
final class ElysiumTestPicture {
    private var white: CVPixelBuffer?, black: CVPixelBuffer?
    init(_ w: Int, _ h: Int) {
        func one(_ v: Int32) -> CVPixelBuffer? {
            var b: CVPixelBuffer?
            CVPixelBufferCreate(nil, w, h, kCVPixelFormatType_32BGRA, [kCVPixelBufferIOSurfacePropertiesKey: [:]] as CFDictionary, &b)
            guard let b else { return nil }
            CVPixelBufferLockBaseAddress(b, [])
            memset(CVPixelBufferGetBaseAddress(b), v, CVPixelBufferGetDataSize(b))
            CVPixelBufferUnlockBaseAddress(b, [])
            return b
        }
        white = one(255)
        black = one(0)
    }
    func frame(_ at: CMTime, flash: Bool, of other: CVPixelBuffer? = nil) -> CMSampleBuffer? {
        guard let p = other ?? (flash ? white : black) else { return nil }
        var kind: CMVideoFormatDescription?
        CMVideoFormatDescriptionCreateForImageBuffer(allocator: nil, imageBuffer: p, formatDescriptionOut: &kind)
        var time = CMSampleTimingInfo(duration: .invalid, presentationTimeStamp: at, decodeTimeStamp: .invalid)
        var b: CMSampleBuffer?
        guard let kind else { return nil }
        CMSampleBufferCreateReadyWithImageBuffer(allocator: nil, imageBuffer: p, formatDescription: kind, sampleTiming: &time, sampleBufferOut: &b)
        return b
    }
    static func beep(_ range: Range<Int>, _ began: CMTime) -> ElysiumSound {
        let s = range.map { i -> Float in i % 48000 < 4800 ? 0.5 * sinf(Float(i % 48000) * 2 * .pi * 1000 / 48000) : 0 }
        return ElysiumSound(samples: s, channels: 1, at: began + CMTime(value: CMTimeValue(range.lowerBound), timescale: 48000))
    }
}

/// The movie file: a picture and its sound, kept together by the clock both
/// came with. A pause ends a stretch of time and the next begins at the first
/// picture after it; each stretch is moved to where the last one ended, its
/// picture and its sound by the same amount. The sound is one unbroken run of
/// samples: a sample is doubled or left out when the microphone's own clock
/// has wandered from the session's by half a millisecond, so a long take
/// stays together. On one queue.
final class ElysiumFilm {
    private struct Stretch {
        let asked: CMTime
        var start: CMTime?
        var end: CMTime?
        /// Taken from a sample's time to give its place in the file.
        var shift = CMTime.zero
    }
    static let rate = 48000
    let path: String
    private let writer: AVAssetWriter
    /// nil for a file with only the sound: what the camera saw is in no file.
    private let picture: AVAssetWriterInput?
    private var sound: AVAssetWriterInput?
    private let wantsSound: Bool
    private var stretches: [Stretch] = []
    private var began = false
    private var held: [ElysiumSound] = []
    private var channels = 0
    /// Sound for the file that the writer wasn't ready for, and how many
    /// frames of it have been given a place.
    private var waiting: [Float] = []
    private var placed = 0
    private var given = 0
    private var early: [CMSampleBuffer] = []
    private var lastPicture = CMTime.negativeInfinity
    private(set) var dropped = 0

    init(_ path: String, picture settings: [String: Any]?, sound: Bool) throws {
        guard path.hasPrefix("/") else { throw ElysiumWav.Problem(why: "record() takes a full path, such as /Users/ann/take.mov, not \(path)") }
        guard path.lowercased().hasSuffix(".mov") else { throw ElysiumWav.Problem(why: "a camera records to a .mov, not \(path)") }
        guard !FileManager.default.fileExists(atPath: path) else { throw ElysiumWav.Problem(why: "there's already a file at \(path)") }
        guard FileManager.default.isWritableFile(atPath: (path as NSString).deletingLastPathComponent) else { throw ElysiumWav.Problem(why: "\(path) can't be written: there's no such folder, or it's not the app's to write in") }
        self.path = path
        wantsSound = sound
        writer = try AVAssetWriter(outputURL: URL(fileURLWithPath: path), fileType: .mov)
        // What's written each second plays even if the app never finishes it.
        writer.movieFragmentInterval = CMTime(value: 1, timescale: 1)
        guard var settings else { picture = nil; return }
        var more = settings[AVVideoCompressionPropertiesKey] as? [String: Any] ?? [:]
        // A whole picture each second: quick to go to while editing.
        more[AVVideoMaxKeyFrameIntervalDurationKey] = 1
        // In the order they're shown: otherwise the pictures of a file that
        // was never finished (a crash) come two frames late.
        more[AVVideoAllowFrameReorderingKey] = false
        settings[AVVideoCompressionPropertiesKey] = more
        let p = AVAssetWriterInput(mediaType: .video, outputSettings: settings)
        p.expectsMediaDataInRealTime = true
        p.mediaTimeScale = 90000
        picture = p
        guard writer.canAdd(p) else { throw ElysiumWav.Problem(why: "this Mac can't write the camera's picture") }
        writer.add(p)
    }

    /// Whether the next picture can be taken (a test that feeds it faster than a camera waits for this).
    var ready: Bool { !began || picture?.isReadyForMoreMediaData ?? true }

    var running: Bool { stretches.last.map { $0.end == nil } ?? false }

    /// Seconds of the file, up to now.
    func seconds(at now: CMTime) -> Double {
        stretches.reduce(0) { t, s in s.start.map { t + max(0, ((s.end ?? now) - $0).seconds) } ?? t }
    }
    var length: Double { seconds(at: lastPicture) }

    var problem: String? {
        guard writer.status == .failed else { return nil }
        let e = writer.error as NSError?
        let full = e?.code == AVError.diskFull.rawValue || (e?.userInfo[NSUnderlyingErrorKey] as? NSError)?.code == Int(ENOSPC)
        return full ? "the disk is full" : "the recording can't be written: \(e?.localizedDescription ?? "")"
    }

    /// Where a picture that was seen is in the file, in seconds; nil if it's in no stretch.
    func place(_ t: CMTime) -> Double? {
        stretches.first { s in s.start.map { t >= $0 } ?? false && (s.end == nil || t < s.end!) }.map { (t - $0.shift).seconds }
    }

    func go(at t: CMTime) { if !running { stretches.append(Stretch(asked: t)) } }
    func halt(at t: CMTime) { if running { stretches[stretches.count - 1].end = t } }

    func lost(_ t: CMTime) { if stretches.contains(where: { t >= $0.asked && ($0.end == nil || t < $0.end!) }) { dropped += 1 } }

    func see(_ b: CMSampleBuffer) {
        let t = CMSampleBufferGetPresentationTimeStamp(b)
        for i in stretches.indices {
            let s = stretches[i]
            if let end = s.end, t >= end { continue }
            if s.start == nil {
                guard t >= s.asked else { continue }
                let before = stretches[..<i].reduce(CMTime.zero) { sum, s in s.start.map { sum + (s.end! - $0) } ?? sum }
                stretches[i].start = t
                stretches[i].shift = t - before
                settle()
            }
            guard t >= stretches[i].start! else { continue }
            lastPicture = max(lastPicture, t)
            var time = CMSampleTimingInfo(duration: .invalid, presentationTimeStamp: t - stretches[i].shift, decodeTimeStamp: .invalid)
            var moved: CMSampleBuffer?
            CMSampleBufferCreateCopyWithNewTiming(allocator: nil, sampleBuffer: b, sampleTimingEntryCount: 1, sampleTimingArray: &time, sampleBufferOut: &moved)
            guard let moved else { return }
            // (The file can't begin before the sound's channels are known.)
            if !start() { if early.count < 60 { early.append(moved) } else { dropped += 1 } } else { put(moved) }
            return
        }
    }

    private func put(_ b: CMSampleBuffer) {
        guard let picture else { return }
        if !picture.isReadyForMoreMediaData || !picture.append(b) { dropped += 1 }
    }

    /// Whether the file has begun: once there's a picture, and a sound if it has one.
    private func start() -> Bool {
        if began { return writer.status == .writing }
        if wantsSound {
            guard channels > 0 else { return false }
            let s = AVAssetWriterInput(mediaType: .audio, outputSettings: [
                AVFormatIDKey: kAudioFormatLinearPCM, AVSampleRateKey: Self.rate, AVNumberOfChannelsKey: channels, AVLinearPCMBitDepthKey: 24,
                AVLinearPCMIsFloatKey: false, AVLinearPCMIsBigEndianKey: false, AVLinearPCMIsNonInterleaved: false,
            ])
            s.expectsMediaDataInRealTime = true
            guard writer.canAdd(s) else { return false }
            writer.add(s)
            sound = s
        }
        began = true
        guard writer.startWriting() else { return false }
        writer.startSession(atSourceTime: .zero)
        for b in early { put(b) }
        early = []
        return true
    }

    func hear(_ s: ElysiumSound) {
        // (More than two channels: the first two. An interface with eight
        // inputs has its microphone in one of those.)
        var s = s
        if s.channels > 2 {
            let n = s.channels
            s = ElysiumSound(samples: (0..<s.frames).flatMap { [s.samples[$0 * n], s.samples[$0 * n + 1]] }, channels: 2, at: s.at)
        }
        if channels == 0 { channels = s.channels }
        guard s.channels == channels else { return }
        held.append(s)
        settle()
    }

    /// Sound whose stretch has begun goes to its place; the rest waits for a
    /// picture to say where that is.
    private func settle() {
        while let s = held.first {
            let ends = s.at + CMTime(value: CMTimeValue(s.frames), timescale: CMTimeScale(Self.rate))
            if stretches.contains(where: { $0.start == nil && ends > $0.asked && ($0.end == nil || s.at < $0.end!) }) && held.count < 500 { break }
            held.removeFirst()
            for r in stretches {
                guard let from = r.start, ends > from, r.end == nil || s.at < r.end! else { continue }
                func index(_ t: CMTime) -> Int { min(s.frames, max(0, Int(((t - s.at).seconds * Double(Self.rate)).rounded()))) }
                let a = index(from), b = r.end.map(index) ?? s.frames
                if a < b {
                    place(Array(s.samples[(a * channels)..<(b * channels)]), at: Int(((s.at - r.shift).seconds * Double(Self.rate)).rounded()) + a)
                }
            }
        }
        pour()
    }

    private func place(_ new: [Float], at: Int) {
        var new = new
        let off = at - placed
        if off > Self.rate / 100 {
            // Sound that never came (more than 10 ms): silence in its place.
            waiting += [Float](repeating: 0, count: off * channels)
            placed += off
        } else if off < -Self.rate / 100 {
            new.removeFirst(min(new.count, -off * channels))
        } else if off > Self.rate / 2000 {
            new += new.suffix(channels)
        } else if off < -Self.rate / 2000 {
            new.removeLast(min(new.count, channels))
        }
        waiting += new
        placed += new.count / channels
    }

    private func pour() {
        guard !waiting.isEmpty, start(), let sound, sound.isReadyForMoreMediaData, let b = buffer(waiting) else { return }
        if sound.append(b) {
            given += waiting.count / channels
            waiting = []
        }
    }

    private lazy var kind: CMAudioFormatDescription? = {
        var about = AudioStreamBasicDescription(mSampleRate: Double(Self.rate), mFormatID: kAudioFormatLinearPCM, mFormatFlags: kAudioFormatFlagIsFloat | kAudioFormatFlagIsPacked,
                                                mBytesPerPacket: UInt32(4 * channels), mFramesPerPacket: 1, mBytesPerFrame: UInt32(4 * channels), mChannelsPerFrame: UInt32(channels), mBitsPerChannel: 32, mReserved: 0)
        var k: CMAudioFormatDescription?
        CMAudioFormatDescriptionCreate(allocator: nil, asbd: &about, layoutSize: 0, layout: nil, magicCookieSize: 0, magicCookie: nil, extensions: nil, formatDescriptionOut: &k)
        return k
    }()

    private func buffer(_ s: [Float]) -> CMSampleBuffer? {
        var block: CMBlockBuffer?, b: CMSampleBuffer?
        let bytes = s.count * 4
        guard let kind, CMBlockBufferCreateWithMemoryBlock(allocator: nil, memoryBlock: nil, blockLength: bytes, blockAllocator: nil, customBlockSource: nil, offsetToData: 0, dataLength: bytes, flags: kCMBlockBufferAssureMemoryNowFlag, blockBufferOut: &block) == noErr, let block else { return nil }
        guard s.withUnsafeBytes({ CMBlockBufferReplaceDataBytes(with: $0.baseAddress!, blockBuffer: block, offsetIntoDestination: 0, dataLength: bytes) }) == noErr else { return nil }
        CMAudioSampleBufferCreateReadyWithPacketDescriptions(allocator: nil, dataBuffer: block, formatDescription: kind, sampleCount: s.count / channels, presentationTimeStamp: CMTime(value: CMTimeValue(given), timescale: CMTimeScale(Self.rate)), packetDescriptions: nil, sampleBufferOut: &b)
        return b
    }

    /// The file, complete; what went wrong, if something did.
    func finish() -> String? {
        let until = Date().addingTimeInterval(3)
        while !waiting.isEmpty && writer.status == .writing && Date() < until {
            pour()
            if !waiting.isEmpty { Thread.sleep(forTimeInterval: 0.005) }
        }
        guard began, writer.status == .writing else {
            let why = problem ?? "nothing came to record"
            if !began { writer.cancelWriting() }
            return why
        }
        writer.endSession(atSourceTime: CMTime(seconds: length, preferredTimescale: 90000))
        picture?.markAsFinished()
        sound?.markAsFinished()
        let done = DispatchSemaphore(value: 0)
        writer.finishWriting { done.signal() }
        done.wait()
        return writer.status == .completed ? nil : problem ?? "the recording can't be finished"
    }
}
#endif
