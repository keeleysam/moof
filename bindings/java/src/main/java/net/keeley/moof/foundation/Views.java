package net.keeley.moof.foundation;

import com.fasterxml.jackson.core.JsonFactory;
import com.fasterxml.jackson.core.StreamReadConstraints;
import com.fasterxml.jackson.databind.JsonNode;
import com.fasterxml.jackson.databind.ObjectMapper;
import java.io.ByteArrayOutputStream;
import java.io.IOException;
import java.nio.charset.StandardCharsets;
import java.util.ArrayDeque;
import java.util.ArrayList;
import java.util.Collections;
import java.util.Deque;
import java.util.IdentityHashMap;
import java.util.Iterator;
import java.util.List;
import java.util.Map;
import java.util.Objects;
import java.util.Set;
import java.util.TreeMap;

/**
Views as text (spec/foundation/wire.md, "Views"), and when two nodes are the same, and their hash ("Equality and hashes of nodes").

Nothing here calls itself for a node of a node, so no nesting is too deep for it. The same node can be in many places, so what is found of one is kept.
*/
final class Views {
  /** The library reads no longer a view. A node that is used in many places is written in each, so one can be far longer than what it is made of. */
  private static final int MAX_BYTES = 16 << 20;

  /** A constant of a node can nest further than a response does, before compiling refuses it. */
  private static final ObjectMapper CONSTANTS = new ObjectMapper(JsonFactory.builder()
      .streamReadConstraints(StreamReadConstraints.builder().maxNestingDepth(1 << 16).maxStringLength(Integer.MAX_VALUE).maxNameLength(Integer.MAX_VALUE).build())
      .build());

  private Views() {}

  /** A constant, as the text of its value, which is the same for the same one and which nobody can change. */
  record Constant(String wire) {
    static Constant of(Object value) {
      StringBuilder b = new StringBuilder();
      Values.encodeConstant(b, value);
      return new Constant(b.toString());
    }

    JsonNode json() {
      try {
        return CONSTANTS.readTree(wire);
      } catch (IOException e) {
        throw new LibraryException("moof: unreadable constant: " + e.getMessage(), e);
      }
    }

    /** The items of a set can be in any order, and a date can be written in several ways, so two that have either aren't told apart by their texts. */
    @Override
    public boolean equals(Object other) {
      return other instanceof Constant c && (wire.equals(c.wire) || byBytes() && c.byBytes() && compared().equals(c.compared()));
    }

    @Override
    public int hashCode() {
      return byBytes() ? compared().hashCode() : wire.hashCode();
    }

    // a key of a dictionary can be named like a tag, which only takes longer
    private boolean byBytes() {
      return wire.contains("{\"set\":") || wire.contains("{\"date\":");
    }

    private String compared() {
      Item item = new Item();
      item.value(json());
      return item.compared();
    }

    /** A new copy of the value each time. */
    Object value() {
      return NSPredicate.readValue(json());
    }
  }

  // Writing

  /** A node that is being written: its own nodes, which of them is next, and the indexes of those that are written. */
  private static final class Frame {
    final ViewNode node;
    final Object[] fields;
    final List<ViewNode> children;
    final List<Integer> written = new ArrayList<>();
    int next;

    Frame(ViewNode node) {
      this.node = node;
      this.fields = node.fields();
      this.children = children(fields);
    }
  }

  /** The view of a node as the library writes it. */
  static String text(ViewNode root) {
    StringBuilder out = new StringBuilder("{\"nodes\":[");
    Deque<Frame> around = new ArrayDeque<>();
    around.push(new Frame(root));
    int count = 0;
    long size = 0;
    StringBuilder node = new StringBuilder();
    while (!around.isEmpty()) {
      Frame top = around.peek();
      if (top.next < top.children.size()) {
        around.push(new Frame(top.children.get(top.next++)));
        continue;
      }
      around.pop();
      node.setLength(0);
      write(node, top);
      size += Calls.utf8Length(node) + 1;
      if (size > MAX_BYTES) {
        String message = "this predicate is made of more than " + MAX_BYTES + " bytes of parts, and the library reads no more";
        throw new PredicateFormatException(new PredicateError(ErrorCode.COMPILED_TOO_LARGE.code(), message, "request", null), List.of());
      }
      if (count > 0) {
        out.append(',');
      }
      out.append(node);
      Frame parent = around.peek();
      if (parent != null) {
        parent.written.add(count);
      }
      count++;
    }
    return out.append("],\"root\":").append(count - 1).append('}').toString();
  }

  private static void write(StringBuilder b, Frame frame) {
    b.append("{\"").append(frame.node.kind().wireName).append("\":{");
    int next = 0;
    for (int i = 0; i < frame.fields.length; i++) {
      ViewKinds.Field field = frame.node.kind().fields.get(i);
      Object value = frame.fields[i];
      if (value == null && field.type() == ViewKinds.FieldType.OPTIONAL_TEXT) {
        continue;
      }
      if (i > 0) {
        b.append(',');
      }
      b.append('"').append(field.name()).append("\":");
      if (value == null) {
        b.append("null");
      } else if (value instanceof ViewNode) {
        b.append(frame.written.get(next++).intValue());
      } else if (value instanceof List<?> list) {
        b.append('[');
        for (int j = 0; j < list.size(); j++) {
          b.append(j > 0 ? "," : "").append(frame.written.get(next++).intValue());
        }
        b.append(']');
      } else if (value instanceof String text) {
        writeString(b, text);
      } else if (value instanceof Constant constant) {
        b.append(constant.wire());
      } else if (value instanceof Boolean flag) {
        b.append(flag.booleanValue());
      } else {
        b.append(Long.toString(number(value)));
      }
    }
    b.append("}}");
  }

  /** A string as the library writes it, with an escape for half a surrogate pair, which the library then refuses. */
  static void writeString(StringBuilder b, String s) {
    b.append('"');
    for (int i = 0; i < s.length(); i++) {
      char c = s.charAt(i);
      switch (c) {
        case '"' -> b.append("\\\"");
        case '\\' -> b.append("\\\\");
        case '\b' -> b.append("\\b");
        case '\f' -> b.append("\\f");
        case '\n' -> b.append("\\n");
        case '\r' -> b.append("\\r");
        case '\t' -> b.append("\\t");
        default -> {
          if (Character.isHighSurrogate(c) && i + 1 < s.length() && Character.isLowSurrogate(s.charAt(i + 1))) {
            b.append(c).append(s.charAt(++i));
          } else if (c < 0x20 || Character.isSurrogate(c)) {
            String hex = Integer.toHexString(c);
            b.append("\\u").append("0000", hex.length(), 4).append(hex);
          } else {
            b.append(c);
          }
        }
      }
    }
    b.append('"');
  }

  private static long number(Object value) {
    return value instanceof Numbered n ? n.rawValue() : (Long) value;
  }

  // Reading

  /**
  The root of a view that the library wrote. The predicates in it are of the release given.

  A view in which a node isn't used once, by one that comes after it, is refused with an {@link LibraryException}, as is anything else that isn't a view.
  */
  static ViewNode read(JsonNode view, String release) {
    return read(view, release, List.of());
  }

  /** As {@link #read(JsonNode, String)}, with what the library said of the text of what the view is of, which each predicate in it keeps. */
  static ViewNode read(JsonNode view, String release, List<Warning> textWarnings) {
    JsonNode nodes = view.path("nodes");
    List<ViewNode> made = new ArrayList<>(nodes.size());
    boolean[] used = new boolean[nodes.size()];
    int unused = 0;
    for (JsonNode written : nodes) {
      if (!written.isObject() || written.size() != 1) {
        throw unreadable("a node isn't one kind of node");
      }
      String name = written.fieldNames().next();
      ViewKinds kind = kindNamed(name);
      JsonNode values = written.get(name);
      int size = 0;
      Object[] fields = new Object[kind.fields.size()];
      for (int i = 0; i < fields.length; i++) {
        ViewKinds.Field field = kind.fields.get(i);
        JsonNode value = values.get(field.name());
        if (value == null && field.type() == ViewKinds.FieldType.OPTIONAL_TEXT) {
          continue;
        }
        size++;
        if (value == null) {
          throw unreadable("a " + name + " has no " + field.name());
        }
        switch (field.type()) {
          case EXPRESSION -> fields[i] = take(value, made, used, NSExpression.class);
          case OPTIONAL_EXPRESSION -> fields[i] = value.isNull() ? null : take(value, made, used, NSExpression.class);
          case PREDICATE -> fields[i] = take(value, made, used, NSPredicate.class);
          case EXPRESSIONS -> fields[i] = takeAll(value, made, used, NSExpression.class);
          case PREDICATES -> fields[i] = takeAll(value, made, used, NSPredicate.class);
          case VALUE -> fields[i] = constant(value);
          case TEXT, OPTIONAL_TEXT -> fields[i] = require(value.isTextual(), value.asText(), field);
          case BOOL -> fields[i] = require(value.isBoolean(), value.asBoolean(), field);
          case NUMBER -> fields[i] = field.make().apply(require(value.canConvertToLong() && value.isIntegralNumber() && value.asLong() >= 0, value.asLong(), field));
          default -> throw unreadable("a field of no type");
        }
      }
      if (values.size() != size) {
        throw unreadable("a " + name + " doesn't have its fields");
      }
      made.add(switch (kind) {
        case COMPARISON -> new NSComparisonPredicate(fields, release);
        case COMPOUND -> new NSCompoundPredicate(fields, release);
        case CONSTANT -> new NSPredicate(fields, release);
        default -> new NSExpression(kind, fields, release);
      });
      if (made.get(made.size() - 1) instanceof NSPredicate p) {
        p.textWarnings = textWarnings;
      } else {
        ((NSExpression) made.get(made.size() - 1)).textWarnings = textWarnings;
      }
      unused++;
      for (Object value : fields) {
        unused -= value instanceof ViewNode ? 1 : value instanceof List<?> list ? list.size() : 0;
      }
    }
    JsonNode root = view.path("root");
    if (made.isEmpty() || unused != 1 || !root.isIntegralNumber() || root.asLong() != made.size() - 1) {
      throw unreadable("there must be nodes, each of them used once, and root must be the last");
    }
    return made.get(made.size() - 1);
  }

  private static LibraryException unreadable(String detail) {
    return new LibraryException("moof: unreadable view: " + detail);
  }

  private static ViewKinds kindNamed(String name) {
    for (ViewKinds kind : ViewKinds.values()) {
      if (kind.wireName.equals(name)) {
        return kind;
      }
    }
    throw unreadable("there is no such kind of node");
  }

  private static <T> T require(boolean right, T value, ViewKinds.Field field) {
    if (!right) {
      throw unreadable(field.name() + " is of the wrong type");
    }
    return value;
  }

  private static <T extends ViewNode> T take(JsonNode index, List<ViewNode> made, boolean[] used, Class<T> kind) {
    int i = index.isIntegralNumber() && index.canConvertToInt() ? index.asInt() : -1;
    if (i < 0 || i >= made.size() || used[i] || !kind.isInstance(made.get(i))) {
      throw unreadable("a node names one that it can't have");
    }
    used[i] = true;
    return kind.cast(made.get(i));
  }

  private static <T extends ViewNode> List<T> takeAll(JsonNode indexes, List<ViewNode> made, boolean[] used, Class<T> kind) {
    if (!indexes.isArray()) {
      throw unreadable("a list of nodes isn't an array");
    }
    List<T> out = new ArrayList<>(indexes.size());
    for (JsonNode index : indexes) {
      out.add(take(index, made, used, kind));
    }
    return Collections.unmodifiableList(out);
  }

  private static Constant constant(JsonNode value) {
    StringBuilder b = new StringBuilder();
    writeJson(b, value);
    return new Constant(b.toString());
  }

  /** An array or an object that is being written: what is left of it, and what closes it. */
  private record Open(Iterator<?> left, char end) {}

  /** The text of a value that was read. It keeps its own stack, so that a deeply nested value needs none of the thread's. */
  private static void writeJson(StringBuilder b, JsonNode value) {
    Deque<Open> around = new ArrayDeque<>();
    JsonNode next = value;
    while (true) {
      boolean opened = false;
      if (next.isTextual()) {
        writeString(b, next.asText());
      } else if (next.isArray()) {
        b.append('[');
        around.push(new Open(next.elements(), ']'));
        opened = true;
      } else if (next.isObject()) {
        b.append('{');
        around.push(new Open(next.properties().iterator(), '}'));
        opened = true;
      } else {
        b.append(next.asText());
      }
      while (!around.isEmpty() && !around.peek().left().hasNext()) {
        b.append(around.pop().end());
        opened = false;
      }
      Open top = around.peek();
      if (top == null) {
        return;
      }
      if (!opened) {
        b.append(',');
      }
      Object item = top.left().next();
      if (item instanceof Map.Entry<?, ?> member) {
        writeString(b, (String) member.getKey());
        b.append(':');
        next = (JsonNode) member.getValue();
      } else {
        next = (JsonNode) item;
      }
    }
  }

  // Equality and hashes

  /** Whether two nodes are the same. A pair that is in many places is compared once, or two that have each of their nodes twice would take forever. */
  static boolean same(ViewNode a, ViewNode b) {
    Deque<ViewNode[]> left = new ArrayDeque<>();
    Map<ViewNode, Set<ViewNode>> seen = new IdentityHashMap<>();
    left.push(new ViewNode[] {a, b});
    while (!left.isEmpty()) {
      ViewNode[] pair = left.pop();
      ViewNode x = pair[0];
      ViewNode y = pair[1];
      if (x == y || !seen.computeIfAbsent(x, k -> Collections.newSetFromMap(new IdentityHashMap<>())).add(y)) {
        continue;
      }
      if (x.kind() != y.kind()) {
        return false;
      }
      Object[] v;
      Object[] w;
      try {
        v = x.fields();
        w = y.fields();
      } catch (RuntimeException e) {
        // a part that can't be read is only the same as itself
        return false;
      }
      for (int i = 0; i < v.length; i++) {
        if (x.kind().fields.get(i).type() == ViewKinds.FieldType.OPTIONAL_TEXT) {
          continue;
        }
        if (v[i] instanceof ViewNode n && w[i] instanceof ViewNode m) {
          left.push(new ViewNode[] {n, m});
        } else if (v[i] instanceof List<?> n && w[i] instanceof List<?> m) {
          if (n.size() != m.size()) {
            return false;
          }
          for (int j = 0; j < n.size(); j++) {
            left.push(new ViewNode[] {(ViewNode) n.get(j), (ViewNode) m.get(j)});
          }
        } else if (!Objects.equals(v[i], w[i])) {
          return false;
        }
      }
    }
    return true;
  }

  /**
  The hash of a node, which is kept in it. The root's parts have to be readable.

  A part that can't be read counts as 0, as one that is absent does, and then the hashes above it aren't kept.
  */
  static long hash(ViewNode root) {
    // the hashes of this call that aren't kept in their nodes
    Map<ViewNode, Long> partial = new IdentityHashMap<>();
    Deque<ViewNode> left = new ArrayDeque<>();
    left.push(root);
    while (!left.isEmpty()) {
      ViewNode node = left.peek();
      if (node.nodeHash == null && !partial.containsKey(node)) {
        int before = left.size();
        boolean whole = true;
        for (ViewNode child : children(node.fields())) {
          if (child.nodeHash != null) {
            continue;
          }
          if (partial.containsKey(child)) {
            whole = false;
          } else if (child instanceof NSPredicate p && !p.readable()) {
            partial.put(child, 0L);
            whole = false;
          } else {
            left.push(child);
          }
        }
        if (left.size() > before) {
          continue;
        }
        long hash = hashOfFields(node, partial);
        if (whole) {
          node.nodeHash = hash;
        } else {
          partial.put(node, hash);
        }
      }
      left.pop();
    }
    return hashOf(root, partial);
  }

  private static long hashOf(ViewNode node, Map<ViewNode, Long> partial) {
    Long kept = node.nodeHash;
    return kept != null ? kept : partial.get(node);
  }

  /** The nodes of a node, in the order a view has them. */
  private static List<ViewNode> children(Object[] fields) {
    List<ViewNode> children = new ArrayList<>();
    for (Object value : fields) {
      if (value instanceof ViewNode child) {
        children.add(child);
      } else if (value instanceof List<?> list) {
        list.forEach(child -> children.add((ViewNode) child));
      }
    }
    return children;
  }

  /** A 64-bit FNV-1a hash as far as it has got. */
  private static class Fnv {
    long hash = 0xcbf29ce484222325L;

    void one(int b) {
      hash = (hash ^ (b & 0xff)) * 0x100000001b3L;
    }

    void number(long n) {
      for (int i = 0; i < 64; i += 8) {
        one((int) (n >>> i));
      }
    }

    void data(byte[] data) {
      number(data.length);
      for (byte b : data) {
        one(b);
      }
    }

    void text(String text) {
      // half a surrogate pair counts as U+FFFD, as in the other languages
      StringBuilder whole = new StringBuilder(text.length());
      text.codePoints().forEach(c -> whole.appendCodePoint(c >= 0xd800 && c <= 0xdfff ? 0xfffd : c));
      data(whole.toString().getBytes(StandardCharsets.UTF_8));
    }

    /** Adds a set: how many different items there are, and then what {@link #items} adds for them. */
    private void set(JsonNode items) {
      // what each different item is hashed as, by what it is compared by, in the order of those bytes
      Map<String, byte[]> different = new TreeMap<>();
      for (JsonNode value : items) {
        Item item = new Item();
        item.value(value);
        different.put(item.compared(), item.hashed());
      }
      one(10);
      number(different.size());
      items(different);
    }

    /** The sum of the hashes of the items, each started afresh. */
    void items(Map<String, byte[]> different) {
      long sum = 0;
      for (byte[] bytes : different.values()) {
        Fnv item = new Fnv();
        for (byte b : bytes) {
          item.one(b);
        }
        sum += item.hash;
      }
      number(sum);
    }

    /** Adds a constant. What is left to add is on a stack, the next one first: values, and the keys before them. */
    void value(JsonNode constant) {
      Deque<Object> left = new ArrayDeque<>();
      left.push(constant);
      while (!left.isEmpty()) {
        Object next = left.pop();
        if (next instanceof String key) {
          text(key);
          continue;
        }
        JsonNode value = (JsonNode) next;
        if (value.isNull()) {
          one(0);
        } else if (value.isBoolean()) {
          one(1);
          one(value.asBoolean() ? 1 : 0);
        } else if (value.isIntegralNumber()) {
          one(2);
          number(value.asLong());
        } else if (value.isTextual()) {
          one(4);
          text(value.asText());
        } else if (value.isArray()) {
          one(7);
          number(value.size());
          for (int i = value.size() - 1; i >= 0; i--) {
            left.push(value.get(i));
          }
        } else {
          tagged(value.properties().iterator().next(), left);
        }
      }
    }

    private void tagged(Map.Entry<String, JsonNode> value, Deque<Object> left) {
      JsonNode content = value.getValue();
      switch (value.getKey()) {
        case "set" -> set(content);
        case "real" -> {
          one(3);
          double real = switch (content.asText()) {
            case "+Inf" -> Double.POSITIVE_INFINITY;
            case "-Inf" -> Double.NEGATIVE_INFINITY;
            default -> Double.parseDouble(content.asText());
          };
          // every NaN is written the same and has these bits
          number(Double.doubleToLongBits(real));
        }
        case "date" -> {
          one(5);
          text(Values.normalDate(content.asText()));
        }
        case "data" -> {
          one(6);
          data(java.util.Base64.getDecoder().decode(content.asText()));
        }
        default -> {
          one(8);
          number(content.size());
          // they are written in the order of their UTF-8
          List<Map.Entry<String, JsonNode>> members = new ArrayList<>(content.properties());
          for (int i = members.size() - 1; i >= 0; i--) {
            left.push(members.get(i).getValue());
            left.push(members.get(i).getKey());
          }
        }
      }
    }
  }

  /**
  A value on its own, as an item of a set or a constant that is compared: the bytes it is compared by and the bytes its hash is of.

  The two only differ in a set, where the first have the sorted bytes of the different items and the second the sum of their hashes (spec/foundation/wire.md, "Sets").
  */
  private static final class Item extends Fnv {
    private final ByteArrayOutputStream compared = new ByteArrayOutputStream();
    private final ByteArrayOutputStream hashed = new ByteArrayOutputStream();
    private boolean onlyHashed;

    @Override
    void one(int b) {
      if (!onlyHashed) {
        compared.write(b);
      }
      hashed.write(b);
    }

    @Override
    void items(Map<String, byte[]> different) {
      different.keySet().forEach(key -> compared.writeBytes(key.getBytes(StandardCharsets.ISO_8859_1)));
      onlyHashed = true;
      super.items(different);
      onlyHashed = false;
    }

    /** As a string, whose order is that of the bytes. */
    String compared() {
      return compared.toString(StandardCharsets.ISO_8859_1);
    }

    byte[] hashed() {
      return hashed.toByteArray();
    }
  }

  private static long hashOfFields(ViewNode node, Map<ViewNode, Long> partial) {
    Fnv h = new Fnv();
    h.one(node.kind().number);
    Object[] fields = node.fields();
    for (int i = 0; i < fields.length; i++) {
      Object value = fields[i];
      if (node.kind().fields.get(i).type() == ViewKinds.FieldType.OPTIONAL_TEXT) {
        continue;
      }
      if (value == null) {
        h.number(0);
      } else if (value instanceof ViewNode child) {
        h.number(hashOf(child, partial));
      } else if (value instanceof List<?> list) {
        h.number(list.size());
        list.forEach(child -> h.number(hashOf((ViewNode) child, partial)));
      } else if (value instanceof String text) {
        h.text(text);
      } else if (value instanceof Constant constant) {
        h.value(constant.json());
      } else if (value instanceof Boolean flag) {
        h.one(flag ? 1 : 0);
      } else {
        h.number(number(value));
      }
    }
    return h.hash;
  }
}
