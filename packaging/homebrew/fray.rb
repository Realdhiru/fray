class Fray < Formula
  desc "Terminal application and library for AI music stem separation"
  homepage "https://github.com/Realdhiru/fray"
  version "0.1.0"
  license "GPL-3.0-or-later"

  on_macos do
    if Hardware::CPU.arm?
      url "https://github.com/Realdhiru/fray/releases/download/v0.1.0/fray-aarch64-apple-darwin.tar.gz"
      sha256 "0000000000000000000000000000000000000000000000000000000000000000"
    else
      url "https://github.com/Realdhiru/fray/releases/download/v0.1.0/fray-x86_64-apple-darwin.tar.gz"
      sha256 "0000000000000000000000000000000000000000000000000000000000000000"
    end
  end

  on_linux do
    if Hardware::CPU.arm?
      url "https://github.com/Realdhiru/fray/releases/download/v0.1.0/fray-aarch64-unknown-linux-gnu.tar.gz"
      sha256 "0000000000000000000000000000000000000000000000000000000000000000"
    else
      url "https://github.com/Realdhiru/fray/releases/download/v0.1.0/fray-x86_64-unknown-linux-gnu.tar.gz"
      sha256 "0000000000000000000000000000000000000000000000000000000000000000"
    end
  end

  def install
    bin.install "fray"
  end

  test do
    assert_match "fray 0.1.0", shell_output("#{bin}/fray --version")
  end
end
