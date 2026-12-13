# Homebrew tap hosted in this repository (README § Laptop):
#   brew tap chatondearu/fluffmind https://github.com/chatondearu/fluffmind
#   brew install fluffmind
# scripts/bump-formula.sh <version> rewrites the version and the sha256 values (RELEASING.md).
class Fluffmind < Formula
  desc "Self-hostable, Git-backed notes app in one binary"
  homepage "https://github.com/chatondearu/fluffmind"
  version "2.0.0-beta.7"
  license "MIT"

  on_macos do
    on_arm do
      url "https://github.com/chatondearu/fluffmind/releases/download/v#{version}/fluffmind-darwin-arm64.tar.gz"
      sha256 "577430cc4818d547280ddd100a61c8bb28eb6d1ef41a15b12f3edd48710e7550"
    end
    on_intel do
      url "https://github.com/chatondearu/fluffmind/releases/download/v#{version}/fluffmind-darwin-x64.tar.gz"
      sha256 "4da903f48c9e36da33c968e744c21855a5afb87d1d5c04e949887b482cb0ece0"
    end
  end

  # shortcut: no linux-arm64 release asset yet, add it with foam/board/release-arm64-artifacts.md
  on_linux do
    on_intel do
      url "https://github.com/chatondearu/fluffmind/releases/download/v#{version}/fluffmind-linux-x64.tar.gz"
      sha256 "fe87c24efe44b669e9c95a9355a34026a94acc278986e43b71e06fed126324c6"
    end
  end

  def install
    bin.install "fluffmind"
    # The darwin archives also hold Fluffmind.app, the same binary hard-linked (ADR-027).
    on_macos do
      prefix.install "Fluffmind.app"
    end
  end

  def caveats
    app = <<~EOS
      To open Fluffmind from Finder, Launchpad or Spotlight, link the app:
        mkdir -p ~/Applications
        ln -sf "#{opt_prefix}/Fluffmind.app" ~/Applications/
    EOS
    (OS.mac? ? app : "") + <<~EOS
      To start Fluffmind now and at every login (http://127.0.0.1:8788):
        brew services start fluffmind
      Stop it, and its start at login:
        brew services stop fluffmind
      After an upgrade, serve the new version:
        brew services restart fluffmind
      Logs: #{var}/log/fluffmind.log
      With the service running, `fluffmind` opens the running instance: in its own
      window on macOS (closing it leaves the service running), in your browser on Linux.
    EOS
  end

  # `serve`, not the bare command: never opens a browser at login. launchd and systemd give a
  # user service HOME, so the data dir (~/.fluffmind) and the first vault
  # (~/Documents/FluffMind/notes) are the ones of an interactive run.
  service do
    run [opt_bin/"fluffmind", "serve"]
    # Restart after a crash or an error exit, not after a clean stop (SIGTERM, Ctrl+C: exit 0).
    keep_alive successful_exit: false
    # The Homebrew prefix first: Git snapshots use the host `git` from PATH.
    environment_variables PATH: std_service_path_env
    log_path var/"log/fluffmind.log"
    error_log_path var/"log/fluffmind.log"
  end

  test do
    assert_match "fluffmind #{version}", shell_output("#{bin}/fluffmind --version")
  end
end
