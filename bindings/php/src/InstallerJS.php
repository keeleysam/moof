<?php

declare(strict_types=1);

namespace Moof;

/** Installer JS, the JavaScript in a distribution package of macOS. */
final class InstallerJS
{
    /**
     * Compares two version strings as system.compareVersions does: -1 if a comes before b, 0 if they are the same and 1 if a comes after b.
     *
     * The rules are not those of NSNumericSearch: docs/comparing-strings.md shows some of the differences.
     */
    public static function compareVersions(string $a, string $b): int
    {
        $response = Native::call('installerjs_compare_versions', '"a":' . Native::string($a) . ',"b":' . Native::string($b));
        if (isset($response['error'])) {
            throw new \RuntimeException('moof: ' . $response['error']['message']);
        }
        return $response['result'];
    }
}
