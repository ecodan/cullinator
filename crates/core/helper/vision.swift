// cullinator-vision: reads "<key>\t<image path>" lines on stdin, runs Apple's on-device Vision
// requests on each image, and writes one JSON line per input on stdout. Nothing leaves the Mac.
import Foundation
import Vision
import ImageIO

func load(_ path: String) -> CGImage? {
    guard let src = CGImageSourceCreateWithURL(URL(fileURLWithPath: path) as CFURL, nil) else { return nil }
    let opts: [CFString: Any] = [kCGImageSourceCreateThumbnailFromImageAlways: true,
                                 kCGImageSourceThumbnailMaxPixelSize: 512,
                                 kCGImageSourceCreateThumbnailWithTransform: true]
    return CGImageSourceCreateThumbnailAtIndex(src, 0, opts as CFDictionary)
}

func box(_ r: CGRect) -> [Double] { [Double(r.minX), Double(r.minY), Double(r.width), Double(r.height)].map { ($0 * 1000).rounded() / 1000 } }

func analyze(_ path: String) -> [String: Any]? {
    guard let img = load(path) else { return nil }
    let classify = VNClassifyImageRequest()
    let humans = VNDetectHumanRectanglesRequest()
    let faces = VNDetectFaceRectanglesRequest()
    let animals = VNRecognizeAnimalsRequest()
    let text = VNRecognizeTextRequest(); text.recognitionLevel = .fast
    var requests: [VNRequest] = [classify, humans, faces, animals, text]
    var aesth: VNRequest? = nil
    if #available(macOS 15.0, *) { let a = VNCalculateImageAestheticsScoresRequest(); aesth = a; requests.append(a) }
    try? VNImageRequestHandler(cgImage: img).perform(requests)
    var out: [String: Any] = [:]
    out["labels"] = (classify.results ?? []).filter { $0.confidence > 0.25 }.prefix(8)
        .map { ["name": $0.identifier, "conf": (Double($0.confidence) * 100).rounded() / 100] as [String: Any] }
    out["people"] = (humans.results ?? []).map { box($0.boundingBox) }
    out["faces"] = (faces.results ?? []).map { box($0.boundingBox) }
    out["animals"] = (animals.results ?? []).map { ["name": $0.labels.first?.identifier ?? "animal", "box": box($0.boundingBox)] as [String: Any] }
    out["text"] = String((text.results ?? []).compactMap { $0.topCandidates(1).first?.string }.joined(separator: " ").prefix(400))
    if #available(macOS 15.0, *), let a = (aesth as? VNCalculateImageAestheticsScoresRequest)?.results?.first {
        out["utility"] = a.isUtility
        out["aesthetic"] = (Double(a.overallScore) * 100).rounded() / 100
    }
    return out
}

var lines: [String] = []
while let l = readLine() { lines.append(l) }
let lock = NSLock()
DispatchQueue.concurrentPerform(iterations: lines.count) { i in
    let parts = lines[i].split(separator: "\t", maxSplits: 1).map(String.init)
    guard parts.count == 2 else { return }
    var rec: [String: Any] = analyze(parts[1]) ?? ["error": "unreadable"]
    rec["key"] = parts[0]
    if let d = try? JSONSerialization.data(withJSONObject: rec), let s = String(data: d, encoding: .utf8) {
        lock.lock(); print(s); fflush(stdout); lock.unlock()
    }
}
