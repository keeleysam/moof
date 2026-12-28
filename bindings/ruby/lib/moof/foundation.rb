# frozen_string_literal: true

require_relative "native"
require_relative "foundation/errors"
require_relative "foundation/values"
require_relative "foundation/predicate"
require_relative "foundation/strings"
require_relative "foundation/regular_expression"

module Moof
  # NSPredicate, NSRegularExpression and the comparison of strings of Apple's Foundation.
  module Foundation
    # One recorded macOS release.
    Release = Struct.new(:name, :macos, :build, :channel, :sdk, :deployment_target, :arch, :default, keyword_init: true)

    # The macOS releases that a predicate can behave as, oldest first.
    def self.releases
      JSON.parse(Native.releases_json).map { |release| Release.new(**release.transform_keys(&:to_sym)).freeze }
    end
  end
end
