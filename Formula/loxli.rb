class Loxli < Formula
  desc "Loxone Miniserver CLI — control lights, blinds, and automations from your terminal"
  homepage "https://github.com/discostu105/loxli"
  version "0.122.0"
  license "Apache-2.0"

  on_macos do
    if Hardware::CPU.arm?
      url "https://github.com/discostu105/loxli/releases/download/v#{version}/loxli-macos-aarch64"
      sha256 "f51187c382871883d75877c5a250b2b6c7b79f091a324345b537d145aa21676b"
    else
      url "https://github.com/discostu105/loxli/releases/download/v#{version}/loxli-macos-x86_64"
      sha256 "3da8a410cbc46dea83dd188fdad6bd4f54ab216b16e497e52d0883d2343405b4"
    end
  end

  on_linux do
    if Hardware::CPU.arm?
      url "https://github.com/discostu105/loxli/releases/download/v#{version}/loxli-linux-aarch64"
      sha256 "249e142c78404bf8bd7bc6d4df03fd51d82e7bc58d93ba7f9595788d2a1d80f3"
    else
      url "https://github.com/discostu105/loxli/releases/download/v#{version}/loxli-linux-x86_64"
      sha256 "5f84eeb07103e861e92df2f1f1d21d80977767b8c426512c8905e65965c6ee63"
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
