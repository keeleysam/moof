package net.keeley.moof.foundation;

/** One recorded macOS release. */
public record Release(String name, String macos, String build, String channel, String sdk, String deploymentTarget, String arch, boolean isDefault) {}
