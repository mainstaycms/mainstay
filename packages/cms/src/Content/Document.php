<?php

namespace Mainstay\Content;

use Illuminate\Contracts\Support\Arrayable;
use Illuminate\Contracts\Support\Htmlable;
use JsonSerializable;
use Mainstay\Mainstay;

/*
 | A rich text field's value: a ProseMirror document, which is a node tree and
 | therefore data, and the HTML it renders to. Htmlable, so a template prints
 | it with `{{ $entry->body }}` and Blade does not escape the markup it made.
 | JsonSerializable, so `@json`, a JSON response or a page's props carry the
 | tree rather than the `{}` its private property would encode as.
 |
 | The node schema is closed, and it is the one packages/editor/src/schema.ts
 | declares -- the same names, the same nesting, the same attributes -- so a
 | document a seeder writes is one the editor can open. A test holds the two
 | to one fixture.
 |
 | A save refuses a document outside the schema. The renderer still meets
 | one written around the layer, and draws what it cannot trust as nothing:
 | an unknown node, or one whose shape is wrong, renders as nothing, and an
 | unknown mark leaves its text unmarked.
 |
 | An entry's content holds one node more, `block`, a site block at the top
 | level, holding the blocks inside it and any text among them, which the
 | read hands in as its Block and the renderer draws through the block's
 | view. A rich text field holds none.
 */
final class Document implements Arrayable, Htmlable, JsonSerializable
{
    /*
     | Each node's group, what it holds -- a group or a node -- and the
     | attributes it takes. `least` is the fewest children it may have, and
     | `first` the node a list item has to start with: ProseMirror's
     | `block+`, `list_item+` and `paragraph block*`.
     */
    public const NODES = [
        'doc' => ['content' => 'block', 'least' => 1],
        'paragraph' => ['group' => 'block', 'content' => 'inline'],
        'heading' => ['group' => 'block', 'content' => 'inline', 'attrs' => ['level']],
        'blockquote' => ['group' => 'block', 'content' => 'block', 'least' => 1],
        'code_block' => ['group' => 'block', 'content' => 'text'],
        'bullet_list' => ['group' => 'block', 'content' => 'list_item', 'least' => 1],
        'ordered_list' => ['group' => 'block', 'content' => 'list_item', 'least' => 1, 'attrs' => ['order']],
        'list_item' => ['content' => 'block', 'least' => 1, 'first' => 'paragraph'],
        'horizontal_rule' => ['group' => 'block'],
        /* In no group: only a content's doc holds one, at its top level, and
           a block the blocks inside it, among text -- which its field says
           whether it holds. */
        'block' => ['content' => 'block'],
        'hard_break' => ['group' => 'inline'],
        'text' => ['group' => 'inline'],
    ];

    /* In the order ProseMirror sorts a node's marks into when it loads them,
       and so the order they nest in from the outside: a link first, so a link
       over a bold word and a plain one is one link. Only a link takes an
       attribute. */
    private const MARKS = ['link' => ['href'], 'em' => [], 'strong' => [], 'code' => []];

    /* What a node may hold beside its own: a text node its text too. A mark
       holds its type and attrs alone. */
    private const MEMBERS = ['type', 'attrs', 'content', 'marks'];

    /* Every level: a page whose view leaves the title out takes its h1 from
       the text. */
    private const LEVELS = [1, 2, 3, 4, 5, 6];

    /* Whether this is the content the admin's Content tab edits. */
    private bool $editing = false;

    /** @param array<string, Block> $blocks a content's site blocks, by id, the ones inside another among them */
    public function __construct(private array $tree, private array $blocks = []) {}

    /* No text: a paragraph holding nothing, as the editor opens one. */
    public static function empty(): self
    {
        return new self(['type' => 'doc', 'content' => [['type' => 'paragraph']]]);
    }

    /*
     | This content as the admin's Content tab edits it, printed for its
     | editor rather than as the site draws it: a `<script
     | type="application/json">` of the document and each site block's HTML
     | by its id -- the ones inside another too, each on its own -- its
     | @field text marked, and nothing else, which the editor reads and takes
     | the element it sits in over with. Only the entry the tab edits is
     | given one, so a rich text field, and another entry's content, on the
     | same page draw as on the site.
     */
    public function editing(): self
    {
        $document = clone $this;
        $document->editing = true;

        return $document;
    }

    /*
     | The site blocks at the content's top level, in its order: `@foreach
     | ($entry->content?->blocks() ?? [] as $block)`. Each holds the blocks
     | inside it, `$block->inner()`.
     |
     | @return list<Block>
     */
    public function blocks(): array
    {
        $blocks = [];

        foreach (is_array($this->tree['content'] ?? null) ? $this->tree['content'] : [] as $node) {
            if (is_array($node) && ($node['type'] ?? null) === 'block' && isset($this->blocks[$id = $node['attrs']['id'] ?? null])) {
                $blocks[] = $this->blocks[$id];
            }
        }

        return $blocks;
    }

    /* One of the content's site blocks by its id, one inside another
       among them. */
    public function block(string $id): ?Block
    {
        return $this->blocks[$id] ?? null;
    }

    public function toArray(): array
    {
        return $this->tree;
    }

    public function jsonSerialize(): array
    {
        return $this->tree;
    }

    public function toHtml(): string
    {
        if ($this->editing) {
            /* A `</script>` typed in a paragraph stays text inside it. */
            return '<script type="application/json" data-mainstay-content>'.json_encode([
                'doc' => $this->tree,
                'blocks' => (object) app(Mainstay::class)->marked(fn () => array_map(fn (Block $block) => $block->toHtml(), $this->blocks)),
            ], JSON_THROW_ON_ERROR | JSON_HEX_TAG | JSON_HEX_AMP | JSON_UNESCAPED_SLASHES | JSON_UNESCAPED_UNICODE).'</script>';
        }

        return ($this->tree['type'] ?? null) === 'doc' ? $this->node($this->tree) : '';
    }

    /*
     | What is wrong with a tree as a document, worded to follow "The body
     | field", or null for a document the schema holds. The place is the path
     | from the root, `content.2.content.0`, since the one writing it until
     | the editor exists is a person with a nested array open.
     |
     | `$blocks` lets the doc hold site blocks at its top level, as a content
     | does; their id, type and data are its field's to check.
     */
    public static function problem(array $tree, bool $blocks = false): ?string
    {
        if (($tree['type'] ?? null) !== 'doc') {
            return 'is not a document: its root is not a doc node';
        }

        return self::check($tree, 'the root', null, $blocks);
    }

    /*
     | Whether a link may point there: a web, mail or phone address, or a path
     | on this site. Asked of the text before a colon rather than of
     | parse_url(), which finds no scheme in "java\tscript:" -- a string a
     | browser reads as javascript: once it has dropped the tab. An `&` there
     | is refused too: "javascript&#58;" is javascript: to a renderer that
     | writes the href into HTML without escaping it.
     */
    public static function linkable(mixed $href): bool
    {
        return is_string($href)
            && $href !== ''
            && ! preg_match('/[\x00-\x1F\x7F]/', $href)
            && (preg_match('/\A(?:https?|mailto|tel):/i', $href) === 1 || preg_match('#\A[^/?\#]*[:&]#', $href) !== 1);
    }

    private static function check(mixed $node, string $at, ?string $parent, bool $blocks): ?string
    {
        if (! is_array($node) || ! is_string($type = $node['type'] ?? null)) {
            return "has a node at {$at} with no type";
        }

        if (($spec = self::NODES[$type] ?? null) === null) {
            return "has a node at {$at} of a type it does not know: {$type}";
        }

        if (($unknown = array_diff(array_keys($node), [...self::MEMBERS, ...($type === 'text' ? ['text'] : [])])) !== []) {
            return "gives the {$type} at {$at} a member it does not take: ".reset($unknown);
        }

        /* A site block's attributes are its field's to check, as a Blocks
           item is, each where it goes wrong. */
        $attrs = $type === 'block' ? [] : self::member($node, 'attrs');

        if (! is_array($attrs)) {
            return "gives the {$type} at {$at} attrs that are not a map";
        }

        foreach ($attrs as $name => $value) {
            $problem = match (true) {
                ! in_array($name, $spec['attrs'] ?? [], true) => "gives the {$type} at {$at} an attribute it does not take: {$name}",
                $name === 'level' && ! in_array($value, self::LEVELS, true) => "gives the heading at {$at} a level other than 1 to 6",
                $name === 'order' && ! is_int($value) => "gives the ordered_list at {$at} an order that is not a whole number",
                default => null,
            };

            if ($problem !== null) {
                return $problem;
            }
        }

        if ($type === 'text' && (! is_string($node['text'] ?? null) || $node['text'] === '')) {
            return "has a text node at {$at} with no text";
        }

        if (($problem = self::marks(self::member($node, 'marks'), $type, $at, $parent)) !== null) {
            return $problem;
        }

        $content = self::member($node, 'content');

        if (! is_array($content) || ! array_is_list($content)) {
            return "gives the {$type} at {$at} content that is not a list";
        }

        if (! isset($spec['content']) && $content !== []) {
            return "gives the {$type} at {$at} content it cannot hold";
        }

        if (count($content) < ($spec['least'] ?? 0)) {
            return "leaves the {$type} at {$at} empty";
        }

        if (isset($spec['first']) && (($content[0]['type'] ?? null) !== $spec['first'])) {
            return "does not start the {$type} at {$at} with a {$spec['first']}";
        }

        foreach ($content as $index => $child) {
            $place = $at === 'the root' ? "content.{$index}" : "{$at}.content.{$index}";
            $name = is_array($child) && is_string($child['type'] ?? null) ? $child['type'] : null;

            /* A site block is held by a doc or another one alone. */
            $held = match (true) {
                $name === 'block' => $blocks && in_array($type, ['doc', 'block'], true),
                default => $name === null || ! isset(self::NODES[$name]) || $name === $spec['content'] || (self::NODES[$name]['group'] ?? null) === $spec['content'],
            };

            if (! $held) {
                return "puts the {$name} at {$place} in a {$type}, which cannot hold one";
            }

            if (($problem = self::check($child, $place, $type, $blocks)) !== null) {
                return $problem;
            }
        }

        return null;
    }

    /* Only inline content is marked, and a code block's text is not. */
    private static function marks(mixed $marks, string $type, string $at, ?string $parent): ?string
    {
        if (! is_array($marks) || ! array_is_list($marks)) {
            return "gives the {$type} at {$at} marks that are not a list";
        }

        if ($marks === []) {
            return null;
        }

        if ($parent === null || (self::NODES[$parent]['content'] ?? null) !== 'inline') {
            return "marks the {$type} at {$at}, where a ".($parent ?? 'document').' allows no marks';
        }

        $seen = [];

        foreach ($marks as $mark) {
            $name = is_array($mark) ? $mark['type'] ?? null : null;
            $attrs = is_array($mark) ? self::member($mark, 'attrs') : null;

            if (! is_string($name) || ! isset(self::MARKS[$name])) {
                return "marks the {$type} at {$at} with a mark it does not know: ".(is_string($name) ? $name : 'one with no type');
            }

            if (($unknown = array_diff(array_keys($mark), ['type', 'attrs'])) !== []) {
                return "gives the {$name} mark on the {$type} at {$at} a member it does not take: ".reset($unknown);
            }

            if (! is_array($attrs) || array_diff(array_keys($attrs), self::MARKS[$name]) !== []) {
                return "gives the {$name} mark on the {$type} at {$at} attributes it does not take";
            }

            if ($name === 'link' && ! self::linkable($attrs['href'] ?? null)) {
                return "links the {$type} at {$at} to something other than a web, mail or phone address or a path";
            }

            /* ProseMirror sorts marks as it loads them, and refuses one
               written twice. */
            if (isset($seen[$name])) {
                return "marks the {$type} at {$at} {$name} twice";
            }

            $seen[$name] = true;
        }

        return null;
    }

    /* A member left out holds nothing; one given as null is not the map or
       list it has to be, and is named as such. */
    private static function member(array $node, string $name): mixed
    {
        return array_key_exists($name, $node) ? $node[$name] : [];
    }

    private function node(mixed $node): string
    {
        if (! is_array($node) || ! is_array($attrs = $node['attrs'] ?? []) || ! is_array($content = $node['content'] ?? []) || ! array_is_list($content)) {
            return '';
        }

        $inner = fn () => $this->children($content);

        return match ($node['type'] ?? null) {
            'doc' => $inner(),
            'paragraph' => '<p>'.$inner().'</p>',
            'heading' => in_array($level = $attrs['level'] ?? 2, self::LEVELS, true) ? "<h{$level}>".$inner()."</h{$level}>" : '',
            'blockquote' => '<blockquote>'.$inner().'</blockquote>',
            /* Its text alone: a code block's text is not marked. */
            'code_block' => '<pre><code>'.implode(array_map(fn (mixed $text) => $this->text($text), $content)).'</code></pre>',
            'bullet_list' => '<ul>'.$inner().'</ul>',
            'ordered_list' => is_int($order = $attrs['order'] ?? 1) ? ($order === 1 ? '<ol>' : "<ol start=\"{$order}\">").$inner().'</ol>' : '',
            'list_item' => '<li>'.$inner().'</li>',
            'horizontal_rule' => '<hr>',
            'block' => is_string($id = $attrs['id'] ?? null) && isset($this->blocks[$id]) ? $this->blocks[$id]->toHtml() : '',
            'hard_break' => '<br>',
            'text' => $this->text($node),
            default => '',
        };
    }

    private function text(mixed $node): string
    {
        return is_array($node) && ($node['type'] ?? null) === 'text' && is_string($node['text'] ?? null) ? e($node['text']) : '';
    }

    /*
     | Siblings, with the marks they share opened once, the way ProseMirror
     | draws them: a link over a bold word and a plain one is one link, and
     | not two a screen reader announces separately.
     */
    private function children(array $content): string
    {
        $html = '';
        $open = [];

        foreach ($content as $node) {
            $marks = is_array($node) ? $this->tags($node['marks'] ?? []) : [];
            $kept = 0;

            while ($kept < count($open) && $kept < count($marks) && $open[$kept][0] === $marks[$kept][0]) {
                $kept++;
            }

            while (count($open) > $kept) {
                $html .= array_pop($open)[2];
            }

            foreach (array_slice($marks, $kept) as $mark) {
                $html .= $mark[1];
                $open[] = $mark;
            }

            $html .= $this->node($node);
        }

        while ($open !== []) {
            $html .= array_pop($open)[2];
        }

        return $html;
    }

    /*
     | Each mark the renderer knows, as what tells it apart from the next
     | node's, its opening tag and its closing one, outermost first. A link
     | whose href could not have been saved is left out with the marks nobody
     | knows.
     |
     | @return list<array{0: string, 1: string, 2: string}>
     */
    private function tags(mixed $marks): array
    {
        $tags = [];
        $marks = is_array($marks) ? $marks : [];
        $rank = array_flip(array_keys(self::MARKS));

        usort($marks, fn (mixed $a, mixed $b) => ($rank[is_array($a) ? $a['type'] ?? '' : ''] ?? 0) <=> ($rank[is_array($b) ? $b['type'] ?? '' : ''] ?? 0));

        foreach ($marks as $mark) {
            $href = is_array($mark) && is_array($mark['attrs'] ?? null) ? $mark['attrs']['href'] ?? null : null;

            $tag = match (is_array($mark) ? $mark['type'] ?? null : null) {
                'strong' => ['strong', '<strong>', '</strong>'],
                'em' => ['em', '<em>', '</em>'],
                'code' => ['code', '<code>', '</code>'],
                'link' => self::linkable($href) ? ["link {$href}", '<a href="'.e($href).'">', '</a>'] : null,
                default => null,
            };

            if ($tag !== null) {
                $tags[] = $tag;
            }
        }

        return $tags;
    }
}
