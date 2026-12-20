# Homebrew tap

The release workflow writes `vibe-at-home.rb` here. To install:

```bash
brew tap trdarr/vibe-at-home https://github.com/trdarr/vibe-at-home
brew trust --formula trdarr/vibe-at-home/vibe-at-home
brew install vibe-at-home
```

Homebrew 7 refuses to load formulae from a tap nobody trusted; trusting
just this formula is narrower than trusting the whole tap. To update:

```bash
brew upgrade vibe-at-home
```
