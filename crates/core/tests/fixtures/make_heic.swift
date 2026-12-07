// Makes the synthetic HEIC fixture (left half red, right half blue, mid-tone, EXIF orientation and camera
// fields): swiftc -O make_heic.swift -o /tmp/make_heic && /tmp/make_heic live.heic 640 480 6
import ImageIO
import Foundation
import UniformTypeIdentifiers
let a = CommandLine.arguments
let (out, w, h, orient) = (a[1], Int(a[2])!, Int(a[3])!, Int(a[4])!)
let cs = CGColorSpace(name: CGColorSpace.sRGB)!
let ctx = CGContext(data: nil, width: w, height: h, bitsPerComponent: 8, bytesPerRow: 0, space: cs, bitmapInfo: CGImageAlphaInfo.noneSkipLast.rawValue)!
ctx.setFillColor(red: 0.7, green: 0.1, blue: 0.1, alpha: 1); ctx.fill(CGRect(x: 0, y: 0, width: w/2, height: h))
ctx.setFillColor(red: 0.1, green: 0.1, blue: 0.7, alpha: 1); ctx.fill(CGRect(x: w/2, y: 0, width: w - w/2, height: h))
let img = ctx.makeImage()!
let d = CGImageDestinationCreateWithURL(URL(fileURLWithPath: out) as CFURL, UTType.heic.identifier as CFString, 1, nil)!
let props: [CFString: Any] = [
  kCGImagePropertyOrientation: orient,
  kCGImagePropertyTIFFDictionary: [kCGImagePropertyTIFFMake: "Apple", kCGImagePropertyTIFFModel: "iPhone 15 Pro"],
  kCGImagePropertyExifDictionary: [kCGImagePropertyExifDateTimeOriginal: "2025:07:04 12:34:56", kCGImagePropertyExifISOSpeedRatings: [64], kCGImagePropertyExifFNumber: 1.78],
  kCGImageDestinationLossyCompressionQuality: 0.6,
]
CGImageDestinationAddImage(d, img, props as CFDictionary)
precondition(CGImageDestinationFinalize(d))
