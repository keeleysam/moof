package net.keeley.moof.foundation;

import java.io.Serializable;

/** A note about how a predicate was made or evaluated. */
public record Warning(String code, String message) implements Serializable {}
