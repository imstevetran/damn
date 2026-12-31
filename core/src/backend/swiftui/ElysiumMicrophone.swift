// The `microphone` module's host: what an app asks (apphost.tell) and what
// it's told back. Sound comes from an AVCaptureSession, which gives it as
// the device has it (no voice processing) and can take a camera beside the
// microphone, so picture and sound could be recorded together one day.
#if os(macOS)
import AppKit
import AVFoundation

final class ElysiumMicrophones: @unchecked Sendable {
    typealias Tell = @Sendable (_ to: Int, _ value: [String: Any], _ last: Bool) -> Void
    static let shared = ElysiumMicrophones()
    private var open: [Int: ElysiumMicrophone] = [:]
    private var quitting: NSObjectProtocol?

    /// On the main thread. `id` is the ask's, and an open microphone's name.
    func ask(_ id: Int, _ a: [String: Any], _ tell: @escaping Tell) {
        let mic = (a["mic"] as? NSNumber)?.intValue ?? 0
        switch a["act"] as? String {
        case "ask":
            Self.permission { ok in tell(id, ["answer": ok ? "allowed" : "refused"], true) }
        case "devices":
            let chosen = AVCaptureDevice.default(for: .audio)?.uniqueID
            let list = Self.devices().map { ["id": $0.uniqueID, "name": $0.localizedName, "isDefault": $0.uniqueID == chosen] as [String: Any] }
            tell(id, ["devices": list], true)
        case "open":
            let m = ElysiumMicrophone(device: a["device"] as? String) { value, last in tell(id, value, last) }
            open[id] = m
            quitting = quitting ?? NotificationCenter.default.addObserver(forName: NSApplication.willTerminateNotification, object: nil, queue: nil) { [weak self] _ in self?.quit() }
            m.start()
        case "record": open[mic]?.record(a["path"] as? String ?? "")
        case "pause": open[mic]?.pause(true)
        case "resume": open[mic]?.pause(false)
        case "stop": open[mic]?.stop()
        case "close": open.removeValue(forKey: mic)?.close()
        default: break
        }
    }

    /// The app is quitting: every recording is finished.
    func quit() {
        for m in open.values { m.closeNow() }
        open = [:]
    }

    static func devices() -> [AVCaptureDevice] {
        AVCaptureDevice.DiscoverySession(deviceTypes: [.microphone, .external], mediaType: .audio, position: .unspecified).devices
    }

    static func permission(_ done: @escaping @Sendable (Bool) -> Void) {
        // A pretend microphone (below) needs no one's permission.
        if ElysiumMicrophone.pretend { return done(true) }
        switch AVCaptureDevice.authorizationStatus(for: .audio) {
        case .authorized: done(true)
        case .notDetermined: AVCaptureDevice.requestAccess(for: .audio, completionHandler: done)
        default: done(false)
        }
    }
}

/// One open microphone. Everything but its start is on its own queue; the
/// file has another, so a slow disk never holds up the sound.
final class ElysiumMicrophone: NSObject, AVCaptureAudioDataOutputSampleBufferDelegate, @unchecked Sendable {
    /// ELYSIUM_MICROPHONE=tone: a quiet tone in place of a microphone, for
    /// tests (each second's last tenth is as loud as it goes).
    static let pretend = ProcessInfo.processInfo.environment["ELYSIUM_MICROPHONE"] == "tone"
    static let rate = 48000

    private let queue = DispatchQueue(label: "microphone")
    private let device: String?
    private let say: @Sendable ([String: Any], Bool) -> Void
    private var session: AVCaptureSession?
    private var watching: [NSObjectProtocol] = []
    private var clock: DispatchSourceTimer?
    private var closed = false
    /// When sound last came: a device that goes quiet for good has failed.
    private var heard = Date()

    private var file: ElysiumWav?
    /// A record() from before the first sound: the file starts with it.
    private var wanted: String?
    private var paused = false
    private var peak: Float = 0
    private var frames = 0
    private var tone = 0

    init(device: String?, say: @escaping @Sendable ([String: Any], Bool) -> Void) {
        self.device = device
        self.say = say
    }

    func start() {
        ElysiumMicrophones.permission { ok in
            self.queue.async {
                guard !self.closed else { return }
                if !ok { return self.fail("the microphone is refused: System Settings, Privacy & Security, Microphone") }
                self.heard = Date()
                if Self.pretend { self.startTone() } else { self.startSession() }
            }
        }
    }

    private func startSession() {
        let found = device == nil ? AVCaptureDevice.default(for: .audio) : AVCaptureDevice(uniqueID: device!)
        guard let found else { return fail(device == nil ? "there's no microphone" : "that microphone isn't plugged in") }
        let s = AVCaptureSession()
        let out = AVCaptureAudioDataOutput()
        do {
            let input = try AVCaptureDeviceInput(device: found)
            guard s.canAddInput(input), s.canAddOutput(out) else { return fail("\(found.localizedName) can't be used") }
            s.addInput(input)
            s.addOutput(out)
        } catch {
            return fail(error.localizedDescription)
        }
        out.audioSettings = [
            AVFormatIDKey: kAudioFormatLinearPCM, AVSampleRateKey: Self.rate, AVLinearPCMBitDepthKey: 32,
            AVLinearPCMIsFloatKey: true, AVLinearPCMIsBigEndianKey: false, AVLinearPCMIsNonInterleaved: false,
        ]
        out.setSampleBufferDelegate(self, queue: queue)
        let center = NotificationCenter.default
        watching.append(center.addObserver(forName: AVCaptureDevice.wasDisconnectedNotification, object: found, queue: nil) { [weak self] _ in
            self?.queue.async { self?.fail("the microphone was unplugged") }
        })
        watching.append(center.addObserver(forName: AVCaptureSession.runtimeErrorNotification, object: s, queue: nil) { [weak self] n in
            let why = (n.userInfo?[AVCaptureSessionErrorKey] as? Error)?.localizedDescription ?? "the microphone stopped"
            self?.queue.async { self?.fail(why) }
        })
        session = s
        s.startRunning()
        let t = DispatchSource.makeTimerSource(queue: queue)
        t.schedule(deadline: .now() + 1, repeating: 1)
        t.setEventHandler { [weak self] in
            guard let self, Date().timeIntervalSince(self.heard) > 5 else { return }
            self.fail("no sound comes from the microphone")
        }
        t.resume()
        clock = t
    }

    private func startTone() {
        let t = DispatchSource.makeTimerSource(queue: queue)
        let began = Date()
        t.schedule(deadline: .now(), repeating: 0.02)
        t.setEventHandler { [weak self] in
            guard let self else { return }
            let due = Int(Date().timeIntervalSince(began) * Double(Self.rate)) - self.tone
            guard due > 0 else { return }
            let samples = (0..<due).map { i -> Float in
                let n = self.tone + i
                let loud: Float = n % Self.rate >= Self.rate * 9 / 10 ? 1.5 : 0.25
                return loud * sinf(Float(n % Self.rate) * 2 * .pi * 440 / Float(Self.rate))
            }
            self.tone += due
            samples.withUnsafeBufferPointer { self.heard($0, channels: 1) }
        }
        t.resume()
        clock = t
    }

    func captureOutput(_ output: AVCaptureOutput, didOutput buffer: CMSampleBuffer, from connection: AVCaptureConnection) {
        guard !closed, let block = CMSampleBufferGetDataBuffer(buffer), let kind = CMSampleBufferGetFormatDescription(buffer),
              let about = CMAudioFormatDescriptionGetStreamBasicDescription(kind) else { return }
        let bytes = CMBlockBufferGetDataLength(block)
        var samples = [Float](repeating: 0, count: bytes / 4)
        let got = samples.withUnsafeMutableBytes { CMBlockBufferCopyDataBytes(block, atOffset: 0, dataLength: $0.count, destination: $0.baseAddress!) }
        guard got == kCMBlockBufferNoErr else { return }
        samples.withUnsafeBufferPointer { heard($0, channels: max(1, Int(about.pointee.mChannelsPerFrame))) }
    }

    /// Sound came: its level, and its place in the file.
    private func heard(_ s: UnsafeBufferPointer<Float>, channels: Int) {
        heard = Date()
        for v in s { peak = max(peak, abs(v)) }
        if let path = wanted {
            wanted = nil
            do {
                file = try ElysiumWav(path, channels: channels, rate: Self.rate) { [weak self] why in
                    self?.queue.async { self?.fail(why) }
                }
            } catch {
                say(["kind": "failed", "why": (error as? ElysiumWav.Problem)?.why ?? error.localizedDescription, "path": NSNull(), "seconds": 0], false)
            }
        }
        if let file, !paused, file.channels == channels { file.add(s) }
        frames += s.count / channels
        if frames >= Self.rate / 20 {
            frames %= Self.rate / 20
            say(["kind": "level", "level": Double(min(1, peak)), "clipped": peak >= 0.999, "seconds": file?.seconds ?? 0, "recording": file != nil && !paused], false)
            peak = 0
        }
    }

    func record(_ path: String) {
        queue.async {
            guard !self.closed else { return }
            if self.file != nil || self.wanted != nil {
                return self.say(["kind": "failed", "why": "it's recording already: stop it first", "path": NSNull(), "seconds": 0], false)
            }
            self.paused = false
            self.wanted = path
        }
    }

    func pause(_ on: Bool) { queue.async { self.paused = on } }

    func stop() { queue.async { self.finish() } }

    private func finish() {
        wanted = nil
        guard let f = file else { return }
        file = nil
        paused = false
        switch f.finish() {
        case nil: say(["kind": "saved", "path": f.path, "seconds": f.seconds], false)
        case let why?: say(["kind": "failed", "why": why, "path": f.path, "seconds": f.seconds], false)
        }
    }

    /// It can't go on: what was recorded is finished, then it's closed.
    private func fail(_ why: String) {
        guard !closed else { return }
        let f = file
        file = nil
        wanted = nil
        _ = f?.finish()
        end()
        say(["kind": "failed", "why": why, "path": f?.path ?? NSNull(), "seconds": f?.seconds ?? 0] as [String: Any], true)
    }

    private func end() {
        closed = true
        clock?.cancel()
        clock = nil
        for w in watching { NotificationCenter.default.removeObserver(w) }
        watching = []
        session?.stopRunning()
        session = nil
    }

    func close() { queue.async { self.shut() } }

    func closeNow() { queue.sync { self.shut() } }

    private func shut() {
        guard !closed else { return }
        finish()
        end()
        say(["kind": "closed"], true)
    }
}

/// A WAV file (24-bit) written as the sound comes. Its header is brought up
/// to date each second, so a crash leaves a file that plays.
final class ElysiumWav: @unchecked Sendable {
    struct Problem: Error { let why: String }
    let path: String
    let channels: Int
    private let rate: Int
    private let queue = DispatchQueue(label: "microphone.file")
    private let handle: FileHandle
    private let failed: @Sendable (String) -> Void
    /// Bytes of sound given (the microphone's queue) and written (the file's).
    private var given = 0
    private var written = 0
    private var told = 0
    private var problem: String?

    var seconds: Double { Double(given / (channels * 3)) / Double(rate) }

    init(_ path: String, channels: Int, rate: Int, failed: @escaping @Sendable (String) -> Void) throws {
        guard path.hasPrefix("/") else { throw Problem(why: "record() takes a full path, such as /Users/ann/take.wav, not \(path)") }
        let fd = Darwin.open(path, O_WRONLY | O_CREAT | O_EXCL, 0o644)
        guard fd >= 0 else {
            throw Problem(why: errno == EEXIST ? "there's already a file at \(path)" : "\(path) can't be written: \(String(cString: strerror(errno)))")
        }
        self.path = path
        self.channels = channels
        self.rate = rate
        self.failed = failed
        handle = FileHandle(fileDescriptor: fd, closeOnDealloc: true)
        try handle.write(contentsOf: Self.header(0, channels, rate))
    }

    func add(_ s: UnsafeBufferPointer<Float>) {
        // A WAV's sizes are 32 bits: about 4 hours in stereo, 8 in mono.
        guard given + s.count * 3 < 0xFFFF_0000 else {
            return failed("the file is at 4 GB, the most a WAV can hold")
        }
        var d = Data(count: s.count * 3)
        d.withUnsafeMutableBytes { (b: UnsafeMutableRawBufferPointer) in
            for (i, v) in s.enumerated() {
                let n = Int32(max(-8_388_608, min(8_388_607, (v * 8_388_608).rounded())))
                b[i * 3] = UInt8(truncatingIfNeeded: n)
                b[i * 3 + 1] = UInt8(truncatingIfNeeded: n >> 8)
                b[i * 3 + 2] = UInt8(truncatingIfNeeded: n >> 16)
            }
        }
        given += d.count
        queue.async { self.write(d) }
    }

    private func write(_ d: Data) {
        guard problem == nil else { return }
        do {
            try handle.write(contentsOf: d)
            written += d.count
            if written - told >= rate * channels * 3 { try head() }
        } catch {
            problem = "the recording can't be written: \(error.localizedDescription)"
            failed(problem!)
        }
    }

    private func head() throws {
        told = written
        try handle.seek(toOffset: 0)
        try handle.write(contentsOf: Self.header(written, channels, rate))
        try handle.seekToEnd()
    }

    /// Everything on the disk; what went wrong, if something did.
    func finish() -> String? {
        queue.sync {
            do {
                if written % 2 == 1 {
                    try handle.write(contentsOf: Data([0]))
                }
                try head()
                try handle.synchronize()
                try handle.close()
            } catch {
                problem = problem ?? "the recording can't be finished: \(error.localizedDescription)"
            }
            return problem
        }
    }

    private static func header(_ bytes: Int, _ channels: Int, _ rate: Int) -> Data {
        var d = Data()
        func text(_ t: String) { d.append(contentsOf: t.utf8) }
        func number(_ n: Int, _ size: Int) { for i in 0..<size { d.append(UInt8(truncatingIfNeeded: n >> (8 * i))) } }
        text("RIFF"); number(36 + bytes + bytes % 2, 4); text("WAVE")
        text("fmt "); number(16, 4); number(1, 2); number(channels, 2); number(rate, 4)
        number(rate * channels * 3, 4); number(channels * 3, 2); number(24, 2)
        text("data"); number(bytes, 4)
        return d
    }
}
#endif
