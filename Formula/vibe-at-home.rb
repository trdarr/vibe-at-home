class VibeAtHome < Formula
  desc "Deploy vibe-coded apps to the homelab"
  homepage "https://vibe.iiad.cc"
  version "0.2.0"
  if OS.mac? && Hardware::CPU.arm?
    url "https://github.com/trdarr/vibe-at-home/releases/download/v0.2.0/vibe-at-home-aarch64-apple-darwin.tar.xz"
    sha256 "c05511d886f208c02ccf3dd77dca61ffdeed1b1a81a2c47ff148083cd17d8e30"
  end
  license "CC0-1.0"

  BINARY_ALIASES = {
    "aarch64-apple-darwin": {},
  }.freeze

  def target_triple
    cpu = Hardware::CPU.arm? ? "aarch64" : "x86_64"
    os = OS.mac? ? "apple-darwin" : "unknown-linux-gnu"

    "#{cpu}-#{os}"
  end

  def install_binary_aliases!
    BINARY_ALIASES[target_triple.to_sym].each do |source, dests|
      dests.each do |dest|
        bin.install_symlink bin/source.to_s => dest
      end
    end
  end

  def install
    if OS.mac? && Hardware::CPU.arm?
      bin.install "vibe-at-home"
    end

    install_binary_aliases!

    # Homebrew will automatically install these, so we don't need to do that
    doc_files = Dir["README.*", "readme.*", "LICENSE", "LICENSE.*", "CHANGELOG.*"]
    leftover_contents = Dir["*"] - doc_files

    # Install any leftover files in pkgshare; these are probably config or
    # sample files.
    pkgshare.install(*leftover_contents) unless leftover_contents.empty?
  end
end
