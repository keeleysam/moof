# frozen_string_literal: true

require_relative "lib/moof/version"

# tools/ruby-gem.sh builds a gem for each platform from this, with the platform in MOOF_GEM_PLATFORM and the library in lib/moof/native. There is no gem without a library in it.
Gem::Specification.new do |spec|
  spec.name = "moof"
  spec.version = Moof::VERSION
  spec.platform = ENV.fetch("MOOF_GEM_PLATFORM")
  spec.summary = "Know what Apple will say: NSPredicate, NSRegularExpression and version comparison on macOS, Linux and Windows"
  spec.description = "Parses and evaluates NSPredicate format strings as any macOS release since 10.4 does, finds and replaces text with NSRegularExpression, and compares strings and versions the way that NSString and Installer JS do."
  spec.authors = ["Samuel Keeley"]
  spec.homepage = "https://github.com/keeleysam/moof"
  spec.licenses = ["MIT", "Unicode-3.0", "ICU"]
  spec.metadata = {
    "source_code_uri" => spec.homepage,
    "changelog_uri" => "#{spec.homepage}/blob/main/CHANGELOG.md",
    "documentation_uri" => "#{spec.homepage}/blob/main/docs/installing.md#ruby",
    "bug_tracker_uri" => "#{spec.homepage}/issues",
    "rubygems_mfa_required" => "true"
  }
  spec.files = Dir.chdir(__dir__) { Dir["lib/**/*.rb", "lib/moof/native/*", "README.md", "LICENSE", "THIRD-PARTY-NOTICES.txt"] }
  spec.required_ruby_version = ">= 2.6"
  # It comes with Ruby, but since 3.5 as a gem that has to be asked for.
  spec.add_dependency "fiddle", "~> 1.0"
end
