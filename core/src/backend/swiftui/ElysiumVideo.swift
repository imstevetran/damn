// A Video's `parts` and `sound`: an edit, played without making a new file.
import AVFoundation

struct VideoProblem: Error { let why: String }

/// One of a Video's `parts`: from and to in the file's own seconds, and how
/// fast it plays (1 when left out).
struct VideoPart: Sendable {
    let from: Double?, to: Double?, rate: Double
    init(_ v: Value) {
        var r: [String: Value] = [:]
        if case .record(let f) = v { r = f }
        from = r["from"]?.number
        to = r["to"]?.number
        rate = r["rate"]?.number ?? 1
    }
}

/// The parts of a file one after another, with another file's sound in
/// place of its own if there's one (it runs beside the whole file, so it's
/// cut where the picture is).
func videoEdit(_ file: URL, _ voice: URL?, _ parts: [VideoPart]?) async throws -> AVComposition {
    let exact = [AVURLAssetPreferPreciseDurationAndTimingKey: true]
    let source = AVURLAsset(url: file, options: exact)
    let edit = AVMutableComposition()
    let length = try await source.load(.duration)
    let voiced = voice.map { AVURLAsset(url: $0, options: exact) } ?? source
    let picture = try await source.loadTracks(withMediaType: .video).first
    let sound = try await voiced.loadTracks(withMediaType: .audio).first
    if voice != nil && sound == nil { throw VideoProblem(why: "there's no sound in \(voice!.lastPathComponent)") }
    guard picture != nil || sound != nil else { throw VideoProblem(why: "there's nothing to play in \(file.lastPathComponent)") }
    func at(_ s: Double) -> CMTime { CMTime(seconds: s, preferredTimescale: 90000) }
    let pieces = try (parts ?? []).enumerated().compactMap { i, p -> (CMTimeRange, Double)? in
        guard let from = p.from, let to = p.to, from >= 0, to >= from, p.rate >= 0.25, p.rate <= 4 else {
            throw VideoProblem(why: "part \(i + 1) isn't right: {from, to, rate}, in seconds, with to after from and a rate from 0.25 to 4")
        }
        let range = CMTimeRange(start: at(from), end: at(to)).intersection(CMTimeRange(start: .zero, end: length))
        return range.duration > .zero ? (range, p.rate) : nil
    }
    let all = parts == nil ? [(CMTimeRange(start: .zero, end: length), 1)] : pieces
    for (track, kind) in [(picture, AVMediaType.video), (sound, .audio)] {
        guard let track, let into = edit.addMutableTrack(withMediaType: kind, preferredTrackID: kCMPersistentTrackID_Invalid) else { continue }
        if kind == .video { into.preferredTransform = try await track.load(.preferredTransform) }
        // Each track has its own first and last moment, which may not be the file's.
        let has = try await track.load(.timeRange)
        var end = CMTime.zero
        for (range, rate) in all {
            let part = range.intersection(has)
            let long = range.duration
            into.insertEmptyTimeRange(CMTimeRange(start: end, duration: long))
            if part.duration > .zero {
                let lead = part.start - range.start
                into.removeTimeRange(CMTimeRange(start: end + lead, duration: part.duration))
                try into.insertTimeRange(part, of: track, at: end + lead)
            }
            let takes = rate == 1 ? long : CMTimeMultiplyByFloat64(long, multiplier: 1 / rate)
            if rate != 1 { into.scaleTimeRange(CMTimeRange(start: end, duration: long), toDuration: takes) }
            end = end + takes
        }
    }
    return edit
}
