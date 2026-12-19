class Loxli < Formula
  desc "Loxone Miniserver CLI — control lights, blinds, and automations from your terminal"
  homepage "https://github.com/discostu105/loxli"
  version "0.110.0"
  license "Apache-2.0"

  on_macos do
    if Hardware::CPU.arm?
      url "https://github.com/discostu105/loxli/releases/download/v#{version}/loxli-macos-aarch64"
      sha256 "6832416ea7def0fbb016426c0486ece651c4cadae9b569a266987c09012ce2f7"
    else
      url "https://github.com/discostu105/loxli/releases/download/v#{version}/loxli-macos-x86_64"
      sha256 "cd3287978252b9af7ec9dda80a661ba263eeb65a04c16f12b53bc0111ddd4a01"
    end
  end

  on_linux do
    if Hardware::CPU.arm?
      url "https://github.com/discostu105/loxli/releases/download/v#{version}/loxli-linux-aarch64"
      sha256 "07d166ee3a1c1e8b5eb1f94c9e76f6229343cb2d0db892eef12fd7d8ff097d1a"
    else
      url "https://github.com/discostu105/loxli/releases/download/v#{version}/loxli-linux-x86_64"
      sha256 "d59ad8f737e33e87e46b6b35749fa2c609b839300a70aadf06100a2fdf6a5f6b"
    end
  end

  def install
    binary = Dir.glob("loxli-*").first || "loxli"
    chmod 0755, binary
    bin.install binary => "loxli"
    bin.install_symlink "loxli" => "lox" # the old name

    generate_completions_from_executable(bin/"loxli", "completions")
  end

  test do
    assert_match "loxli", shell_output("#{bin}/loxli --help")
  end
end
