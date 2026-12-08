# Homebrew tap hosted in this repository (README § Laptop):
#   brew tap chatondearu/fluffmind https://github.com/chatondearu/fluffmind
#   brew install fluffmind
# scripts/bump-formula.sh <version> rewrites the version and the sha256 values (RELEASING.md).
class Fluffmind < Formula
  desc "Self-hostable, Git-backed notes app in one binary"
  homepage "https://github.com/chatondearu/fluffmind"
  version "2.0.0-beta.3"
  license "MIT"

  on_macos do
    on_arm do
      url "https://github.com/chatondearu/fluffmind/releases/download/v#{version}/fluffmind-darwin-arm64.tar.gz"
      sha256 "d14619d664e808bff18b399fde402e5f86f872e8d5b67f15735686544aaf5514"
    end
    on_intel do
      url "https://github.com/chatondearu/fluffmind/releases/download/v#{version}/fluffmind-darwin-x64.tar.gz"
      sha256 "d45265d93944f53f7c177bad94ca605031e2185c63268a632a7723a6226905c0"
    end
  end

  # shortcut: no linux-arm64 release asset yet, add it with foam/board/release-arm64-artifacts.md
  on_linux do
    on_intel do
      url "https://github.com/chatondearu/fluffmind/releases/download/v#{version}/fluffmind-linux-x64.tar.gz"
      sha256 "81fed1b295a3345e3806426bcde65d46e0cd3822ee7b6631b9b7605cf54247ff"
    end
  end

  def install
    bin.install "fluffmind"
  end

  test do
    assert_match "fluffmind #{version}", shell_output("#{bin}/fluffmind --version")
  end
end
