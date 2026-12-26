class Loxli < Formula
  desc "Loxone Miniserver CLI — control lights, blinds, and automations from your terminal"
  homepage "https://github.com/discostu105/loxli"
  version "0.120.0"
  license "Apache-2.0"

  on_macos do
    if Hardware::CPU.arm?
      url "https://github.com/discostu105/loxli/releases/download/v#{version}/loxli-macos-aarch64"
      sha256 "e91c89285aa3d9f5298531fe8a29851c5c095228d473d3bd5ed02953deffc282"
    else
      url "https://github.com/discostu105/loxli/releases/download/v#{version}/loxli-macos-x86_64"
      sha256 "82272d5b25b611b446dfdcf3301b8b990bac39f083e7fe98ea3b88bc147d1159"
    end
  end

  on_linux do
    if Hardware::CPU.arm?
      url "https://github.com/discostu105/loxli/releases/download/v#{version}/loxli-linux-aarch64"
      sha256 "baa3e9fa776fedd3b22da993a6ad673ae47916b1d488f89858b10dbefd1b58d9"
    else
      url "https://github.com/discostu105/loxli/releases/download/v#{version}/loxli-linux-x86_64"
      sha256 "88057a0b324250547ce3971c55b77ab59c7124c31fea232f7b6bf79d5e0228d7"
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
