# frozen_string_literal: true

require_relative "native"

module Moof
  # Installer JS, the JavaScript in a distribution package of macOS.
  module InstallerJS
    module_function

    # Compares two version strings as system.compareVersions does: -1 if a comes before b, 0 if they are the same and 1 if a comes after b.
    #
    # The rules are not those of NSNumericSearch: docs/comparing-strings.md shows some of the differences.
    def compare_versions(a, b)
      response = Native.call("installerjs_compare_versions", %({"a":#{Native.string("a", a)},"b":#{Native.string("b", b)}}))
      response["error"] ? raise("moof: #{response["error"]["message"]}") : response["result"]
    end
  end
end
