package net.keeley.moof.foundation;

/** What an {@link NSPredicate} and an {@link NSExpression} have in common: a kind, and the fields that {@link ViewKinds} lists for it. */
abstract sealed class ViewNode permits NSPredicate, NSExpression {
  /** The hash of the node, or null until it is asked for. */
  volatile Long nodeHash;

  abstract ViewKinds kind();

  /** The values of the kind's fields, in order: a node, a list of nodes, a String, a Boolean, a {@link Numbered} or a Long, a {@link Views.Constant}, or null for an expression that isn't there. A predicate that has none reads them from the library. */
  abstract Object[] fields();

  /** Where a field is among those of the kind, or -1 if it has none of that name. */
  final int indexOf(String name) {
    for (int i = 0; i < kind().fields.size(); i++) {
      if (kind().fields.get(i).name().equals(name)) {
        return i;
      }
    }
    return -1;
  }

  final Object field(String name) {
    return fields()[indexOf(name)];
  }
}
