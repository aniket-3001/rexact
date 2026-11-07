class Rexact < Formula
  desc "Prove regex equivalence with evidence, find ReDoS, compare dialects"
  homepage "https://github.com/aniket-3001/rexact"
  version "0.2.0"
  license any_of: ["MIT", "Apache-2.0"]

  on_macos do
    on_arm do
      url "https://github.com/aniket-3001/rexact/releases/download/v0.2.0/rexact-macos-arm64"
      sha256 "d8a5b7ee9332ed7dd64af129e93a99a119e7c370a49187f9a92d85281699ee6a"
    end
  end
  on_linux do
    on_intel do
      url "https://github.com/aniket-3001/rexact/releases/download/v0.2.0/rexact-linux-x86_64"
      sha256 "ef1d4f83d049784bd2fe952965ee60c196ef4cbddf52ef3a38c61a5092a59491"
    end
  end

  def install
    bin.install Dir["rexact-*"].first => "rexact"
  end

  test do
    assert_match "EQUIVALENT", shell_output("#{bin}/rexact equiv a a")
  end
end
