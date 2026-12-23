// swift-tools-version:6.2
import PackageDescription

let package = Package(
    name: "MasryDictate",
    platforms: [.macOS(.v14)],
    dependencies: [
        .package(url: "https://github.com/ml-explore/mlx-swift", .upToNextMinor(from: "0.33.0")),
        .package(url: "https://github.com/ml-explore/mlx-swift-lm", .upToNextMinor(from: "3.33.0")),
        .package(url: "https://github.com/Neywa-Labs/mlx-audio-swift.git", revision: "ea001a1087a813abd1d73d7267fb9f807bddb319"),
        .package(url: "https://github.com/huggingface/swift-huggingface", from: "1.0.1"),
        .package(url: "https://github.com/huggingface/swift-transformers", from: "1.4.0"),
    ],
    targets: [
        .target(
            name: "MasryEngine",
            dependencies: [
                .product(name: "MLX", package: "mlx-swift"),
                .product(name: "MLXLLM", package: "mlx-swift-lm"),
                .product(name: "MLXLMCommon", package: "mlx-swift-lm"),
                .product(name: "MLXHuggingFace", package: "mlx-swift-lm"),
                .product(name: "HuggingFace", package: "swift-huggingface"),
                .product(name: "Tokenizers", package: "swift-transformers"),
                .product(name: "MLXAudioSTT", package: "mlx-audio-swift"),
                .product(name: "MLXAudioCore", package: "mlx-audio-swift"),
                "MasryKit",
            ]
        ),
        .target(name: "MasryKit"),
        .executableTarget(name: "MasryDictate", dependencies: ["MasryEngine", "MasryKit"]),
        .executableTarget(name: "TranslatorEval", dependencies: ["MasryEngine"]),
        .testTarget(name: "MasryKitTests", dependencies: ["MasryKit"]),
    ],
    swiftLanguageModes: [.v5]
)
