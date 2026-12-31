// The `tracking` module's host: where a person's face, hands and body are,
// found by the system's own Vision, on this Mac.
#if os(macOS)
import AppKit
import AVFoundation
import Vision

/// What's looked for in each picture.
struct ElysiumLooks: Sendable {
    var face = true, hands = true, body = true

    init(_ v: Any?) {
        guard let r = v as? [String: Any] else { return }
        // (A camera's "track" is {} or true for all of it.)
        face = r["face"] as? Bool ?? true
        hands = r["hands"] as? Bool ?? true
        body = r["body"] as? Bool ?? true
    }

    /// One picture's record. Places are 0 to 1 across and down the picture;
    /// left and right are the person's own.
    func find(_ picture: CVPixelBuffer, _ way: CGImagePropertyOrientation, at time: Double) -> [String: Any] {
        var out: [String: Any] = ["time": (time * 10000).rounded() / 10000, "face": NSNull(), "hands": [Any](), "body": NSNull()]
        let faces = VNDetectFaceRectanglesRequest(), hand = VNDetectHumanHandPoseRequest(), pose = VNDetectHumanBodyPoseRequest()
        hand.maximumHandCount = 2
        var asks: [VNRequest] = []
        if face { asks.append(faces) }
        if hands { asks.append(hand) }
        if body { asks.append(pose) }
        let handler = VNImageRequestHandler(cvPixelBuffer: picture, orientation: way)
        guard !asks.isEmpty, (try? handler.perform(asks)) != nil else { return out }
        // (The one nearest the camera, if there are several.)
        if face, let f = faces.results?.max(by: { $0.boundingBox.width < $1.boundingBox.width }) {
            // (The finder knows which way the face looks; its points are a second look.)
            let points = VNDetectFaceLandmarksRequest()
            points.inputFaceObservations = [f]
            try? handler.perform([points])
            out["face"] = Self.face(f, points.results?.first?.landmarks)
        }
        if hands { out["hands"] = (hand.results ?? []).map(Self.hand) }
        if body, let b = pose.results?.max(by: { $0.confidence < $1.confidence }), let all = try? b.recognizedPoints(.all) {
            let names: [(VNHumanBodyPoseObservation.JointName, String)] = [
                (.nose, "nose"), (.neck, "neck"), (.leftEye, "leftEye"), (.rightEye, "rightEye"), (.leftEar, "leftEar"), (.rightEar, "rightEar"),
                (.leftShoulder, "leftShoulder"), (.rightShoulder, "rightShoulder"), (.leftElbow, "leftElbow"), (.rightElbow, "rightElbow"),
                (.leftWrist, "leftWrist"), (.rightWrist, "rightWrist"), (.leftHip, "leftHip"), (.rightHip, "rightHip"),
            ]
            var r: [String: Any] = ["confidence": Self.short(Double(b.confidence))]
            for (n, name) in names { r[name] = Self.point(all[n]) }
            out["body"] = r
        }
        return out
    }

    private static func short(_ v: Double) -> Double { v.isFinite ? (v * 10000).rounded() / 10000 : 0 }
    private static func at(_ p: CGPoint) -> [String: Any] { ["x": short(p.x), "y": short(1 - p.y)] }
    private static func point(_ p: VNRecognizedPoint?) -> Any {
        guard let p, p.confidence > 0 else { return NSNull() }
        return ["x": short(p.location.x), "y": short(1 - p.location.y), "confidence": short(Double(p.confidence))]
    }

    private static func face(_ f: VNFaceObservation, _ l: VNFaceLandmarks2D?) -> [String: Any] {
        let b = f.boundingBox
        func degrees(_ n: NSNumber?) -> Any { n.map { short($0.doubleValue * 180 / .pi) } ?? NSNull() }
        func points(_ r: VNFaceLandmarkRegion2D?) -> [[String: Any]] {
            (r?.normalizedPoints ?? []).map { at(CGPoint(x: b.minX + $0.x * b.width, y: b.minY + $0.y * b.height)) }
        }
        // (Vision calls the picture's left the face's left; a body's left is its own.)
        return [
            "x": short(b.minX), "y": short(1 - b.maxY), "width": short(b.width), "height": short(b.height), "confidence": short(Double(f.confidence)),
            "turn": degrees(f.yaw), "tilt": degrees(f.roll), "nod": degrees(f.pitch),
            "pointsConfidence": short(Double(l?.confidence ?? 0)),
            "outerLips": points(l?.outerLips), "innerLips": points(l?.innerLips), "leftEye": points(l?.rightEye), "rightEye": points(l?.leftEye),
            "leftPupil": points(l?.rightPupil).first ?? NSNull(), "rightPupil": points(l?.leftPupil).first ?? NSNull(),
            "leftBrow": points(l?.rightEyebrow), "rightBrow": points(l?.leftEyebrow), "nose": points(l?.nose), "outline": points(l?.faceContour),
        ] as [String: Any]
    }

    private static func hand(_ h: VNHumanHandPoseObservation) -> [String: Any] {
        let names: [(VNHumanHandPoseObservation.JointName, String)] = [
            (.wrist, "wrist"), (.thumbCMC, "thumb1"), (.thumbMP, "thumb2"), (.thumbIP, "thumb3"), (.thumbTip, "thumbTip"),
            (.indexMCP, "index1"), (.indexPIP, "index2"), (.indexDIP, "index3"), (.indexTip, "indexTip"),
            (.middleMCP, "middle1"), (.middlePIP, "middle2"), (.middleDIP, "middle3"), (.middleTip, "middleTip"),
            (.ringMCP, "ring1"), (.ringPIP, "ring2"), (.ringDIP, "ring3"), (.ringTip, "ringTip"),
            (.littleMCP, "little1"), (.littlePIP, "little2"), (.littleDIP, "little3"), (.littleTip, "littleTip"),
        ]
        let all = (try? h.recognizedPoints(.all)) ?? [:]
        let side: Any = h.chirality == .left ? "left" as Any : h.chirality == .right ? "right" as Any : NSNull()
        var r: [String: Any] = ["side": side, "confidence": short(Double(h.confidence))]
        for (n, name) in names { r[name] = point(all[n]) }
        return r
    }
}

/// Records one to a line, in a file that's never written over.
final class ElysiumLines: @unchecked Sendable {
    let path: String
    private let handle: FileHandle
    private(set) var problem: String?
    init(_ path: String) throws {
        guard path.hasPrefix("/") else { throw ElysiumWav.Problem(why: "tracking is saved to a full path, such as /Users/ann/take.jsonl, not \(path)") }
        let fd = Darwin.open(path, O_WRONLY | O_CREAT | O_EXCL, 0o644)
        guard fd >= 0 else { throw ElysiumWav.Problem(why: errno == EEXIST ? "there's already a file at \(path)" : "\(path) can't be written: \(String(cString: strerror(errno)))") }
        self.path = path
        handle = FileHandle(fileDescriptor: fd, closeOnDealloc: true)
    }
    func add(_ r: [String: Any]) {
        guard problem == nil, var d = try? JSONSerialization.data(withJSONObject: r, options: [.sortedKeys]) else { return }
        d.append(10)
        do { try handle.write(contentsOf: d) } catch { problem = "the tracking can't be written: \(error.localizedDescription)" }
    }
    func close() { try? handle.close() }
}

/// The live camera, followed: one picture at a time on a queue of its own, the
/// newest when it's free, so neither the recording nor the preview waits for it.
final class ElysiumWatcher: @unchecked Sendable {
    private let looks: ElysiumLooks
    private let queue = DispatchQueue(label: "tracking", qos: .userInitiated)
    private let lock = NSLock()
    private var busy = false
    private var lines: ElysiumLines?
    private(set) var missed = 0
    private let say: @Sendable ([String: Any]) -> Void

    init(_ looks: ElysiumLooks, say: @escaping @Sendable ([String: Any]) -> Void) { self.looks = looks; self.say = say }

    /// Vision reads its models the first time, which can take seconds.
    func warm(_ then: @escaping @Sendable () -> Void) {
        queue.async { [self] in
            if let b = ElysiumTestPicture(320, 180).frame(.zero, flash: false), let p = CMSampleBufferGetImageBuffer(b) { _ = looks.find(p, .up, at: 0) }
            then()
        }
    }

    func save(to path: String) throws { let l = try ElysiumLines(path); queue.sync { lines = l; missed = 0 } }

    /// `place` is the picture's time in the recording, or nil outside one.
    func see(_ b: CMSampleBuffer, at place: Double?) {
        guard let p = CMSampleBufferGetImageBuffer(b) else { return }
        lock.lock()
        defer { lock.unlock() }
        if busy { if place != nil { missed += 1 }; return }
        busy = true
        nonisolated(unsafe) let picture = p
        queue.async { [self] in
            var r = autoreleasepool { looks.find(picture, .up, at: place ?? 0) }
            if place == nil { r["time"] = NSNull() } else { lines?.add(r) }
            r["kind"] = "track"
            say(r)
            lock.lock()
            busy = false
            lock.unlock()
        }
    }

    /// The file is complete: its path, how many pictures had no turn, and what went wrong.
    func finish() -> (path: String, missed: Int, why: String?)? {
        queue.sync {
            guard let l = lines else { return nil }
            lines = nil
            l.close()
            return (l.path, missed, l.problem)
        }
    }
}

/// A video file followed from its start to its end, three pictures at a time.
final class ElysiumFollow: @unchecked Sendable {
    private let path: String, save: String?, looks: ElysiumLooks
    private let say: @Sendable ([String: Any], Bool) -> Void
    private let lock = NSLock()
    private var stopped = false

    init(_ a: [String: Any], say: @escaping @Sendable ([String: Any], Bool) -> Void) {
        path = a["path"] as? String ?? ""
        save = a["save"] as? String
        looks = ElysiumLooks(a["options"])
        self.say = say
    }

    func stop() { lock.lock(); stopped = true; lock.unlock() }
    private var over: Bool { lock.lock(); defer { lock.unlock() }; return stopped }

    static func way(_ t: CGAffineTransform) -> CGImagePropertyOrientation {
        switch (t.a.rounded(), t.b.rounded(), t.c.rounded(), t.d.rounded()) {
        case (0, 1, -1, 0): .right
        case (0, -1, 1, 0): .left
        case (-1, 0, 0, -1): .down
        default: .up
        }
    }

    func start() {
        Task.detached(priority: .userInitiated) { [self] in
            do { try await follow() } catch {
                say(["kind": "failed", "why": (error as? ElysiumWav.Problem)?.why ?? error.localizedDescription], true)
            }
        }
    }

    private func follow() async throws {
        guard FileManager.default.fileExists(atPath: path) else { throw ElysiumWav.Problem(why: "there's no file \(path)") }
        let asset = AVURLAsset(url: URL(fileURLWithPath: path))
        guard let track = try await asset.loadTracks(withMediaType: .video).first else { throw ElysiumWav.Problem(why: "there's no picture in \(path)") }
        let (turn, length) = try await (track.load(.preferredTransform), asset.load(.duration).seconds)
        let way = Self.way(turn)
        let reader = try AVAssetReader(asset: asset)
        let out = AVAssetReaderTrackOutput(track: track, outputSettings: [kCVPixelBufferPixelFormatTypeKey as String: kCVPixelFormatType_420YpCbCr8BiPlanarVideoRange])
        out.alwaysCopiesSampleData = false
        reader.add(out)
        let lines = try save.map(ElysiumLines.init)
        guard reader.startReading() else { throw reader.error ?? ElysiumWav.Problem(why: "\(path) can't be read") }
        var batch: [[String: Any]] = [], count = 0, told = Date()
        func tell(_ all: Bool) {
            guard !batch.isEmpty, all || Date().timeIntervalSince(told) > 0.25 else { return }
            let to = batch.last?["time"] as? Double ?? 0
            say(["kind": "frames", "frames": lines == nil ? batch : [], "count": count, "time": to, "done": length > 0 ? min(1, to / length) : 1] as [String: Any], false)
            batch = []
            told = Date()
        }
        struct Found: @unchecked Sendable { let i: Int; let r: [String: Any] }
        struct Seen: @unchecked Sendable { let p: CVPixelBuffer }
        try await withThrowingTaskGroup(of: Found.self) { group in
            var next = 0, due = 0, ended = false
            var ready: [Int: [String: Any]] = [:]
            func feed() {
                while !ended, next - due < 3 {
                    if over { ended = true; return }
                    guard let b = out.copyNextSampleBuffer() else { ended = true; return }
                    guard let p = CMSampleBufferGetImageBuffer(b) else { continue }
                    let i = next, seen = Seen(p: p), t = CMSampleBufferGetPresentationTimeStamp(b).seconds, looks = looks
                    next += 1
                    group.addTask { autoreleasepool { Found(i: i, r: looks.find(seen.p, way, at: t)) } }
                }
            }
            feed()
            while let f = try await group.next() {
                ready[f.i] = f.r
                while let r = ready.removeValue(forKey: due) {
                    due += 1
                    count += 1
                    lines?.add(r)
                    if let why = lines?.problem { throw ElysiumWav.Problem(why: why) }
                    batch.append(r)
                }
                tell(false)
                feed()
            }
        }
        lines?.close()
        tell(true)
        if reader.status == .failed { throw reader.error ?? ElysiumWav.Problem(why: "\(path) can't be read to its end") }
        reader.cancelReading()
        say(["kind": "done", "count": count, "stopped": over, "path": save ?? NSNull()] as [String: Any], true)
    }
}

/// `tracking.cutOut`: what stands out in a picture, on nothing, as a PNG.
func elysiumCutOut(_ from: String, _ to: String) -> String? {
    guard let picture = CIImage(contentsOf: URL(fileURLWithPath: from), options: [.applyOrientationProperty: true]) else { return "\(from) isn't a picture that can be read" }
    guard to.hasPrefix("/"), !FileManager.default.fileExists(atPath: to) else { return to.hasPrefix("/") ? "there's already a file at \(to)" : "cutOut saves to a full path, not \(to)" }
    let ask = VNGenerateForegroundInstanceMaskRequest()
    let handler = VNImageRequestHandler(ciImage: picture)
    do {
        try handler.perform([ask])
        guard let r = ask.results?.first, !r.allInstances.isEmpty else { return "nothing stands out in \(from)" }
        let cut = CIImage(cvPixelBuffer: try r.generateMaskedImage(ofInstances: r.allInstances, from: handler, croppedToInstancesExtent: false))
        try CIContext().writePNGRepresentation(of: cut, to: URL(fileURLWithPath: to), format: .RGBA8, colorSpace: CGColorSpace(name: CGColorSpace.sRGB)!)
        return nil
    } catch {
        return error.localizedDescription
    }
}

/// On the main thread: what the `tracking` module asks.
final class ElysiumTrackers: @unchecked Sendable {
    static let shared = ElysiumTrackers()
    private var open: [Int: ElysiumFollow] = [:]
    func ask(_ id: Int, _ a: [String: Any], _ tell: @escaping ElysiumRecorders.Tell) {
        switch a["act"] as? String {
        case "follow":
            let f = ElysiumFollow(a) { value, last in tell(id, value, last) }
            open[id] = f
            f.start()
        case "stop":
            if let on = (a["on"] as? NSNumber)?.intValue { open.removeValue(forKey: on)?.stop() }
        case "cut":
            let from = a["path"] as? String ?? "", to = a["save"] as? String ?? ""
            DispatchQueue.global(qos: .userInitiated).async {
                let why = elysiumCutOut(from, to)
                tell(id, ["why": why ?? NSNull(), "path": why == nil ? to : NSNull()] as [String: Any], true)
            }
        default: break
        }
    }
}
#endif
