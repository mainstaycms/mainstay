<?php

namespace Mainstay\Fields;

use Attribute;
use Closure;
use Mainstay\Content\Document;
use ReflectionProperty;

/*
 | Prose, stored as a ProseMirror document in a json column of its own and read
 | back as a Document. Written as the nested array ProseMirror's toJSON() gives,
 | or as a Document a read handed out.
 |
 | No empty value, as a date has none: the empty document is a paragraph
 | holding nothing, and a field storing one when it was given nothing would
 | print an empty paragraph on every page that left it blank. So an optional
 | body is declared nullable.
 */
#[Attribute(Attribute::TARGET_PROPERTY)]
class RichText extends Field
{
    public function bind(ReflectionProperty $property): static
    {
        $this->stores($property, [Document::class], 'a rich text field stores a Document');

        return parent::bind($property);
    }

    public function column(): array
    {
        return ['json'];
    }

    /* What sync writes into rows a required body is added to: the empty
       document. One write, in development, where a document that prints an
       empty paragraph beats a column that cannot be added -- and the `[]`
       a json column would otherwise be given is not a document at all. */
    public function backfill(): mixed
    {
        return ['type' => 'doc', 'content' => [['type' => 'paragraph']]];
    }

    public function rules(): array
    {
        return [...parent::rules(), 'array', function (string $attribute, mixed $value, Closure $fail) {
            if (is_array($value) && ($problem = $this->problem($value)) !== null) {
                $fail("The :attribute field {$problem}.");
            }
        }];
    }

    /* What is wrong with a tree as this field's document, or null. */
    protected function problem(array $tree): ?string
    {
        return Document::problem($tree);
    }

    /*
     | A document is a tree with a doc at its root and a list of nodes in it.
     | Anything else was written around the layer -- a number, a list, a
     | column that held plain text or blocks before it held documents, text
     | that does not parse -- and reads as no document: null, or, where the
     | property cannot hold null, NotADocument, which a read takes as the
     | field left out.
     */
    public function cast(mixed $value, array $loaded = []): mixed
    {
        if (self::isDocument($value)) {
            return new Document($value);
        }

        return $this->nullable ? null : throw new NotADocument("{$this->name} holds no document.");
    }

    protected static function isDocument(mixed $value): bool
    {
        return is_array($value) && ($value['type'] ?? null) === 'doc'
            && is_array($value['content'] ?? null) && array_is_list($value['content']);
    }

    protected function to(mixed $value): mixed
    {
        return $value instanceof Document ? $value->toArray() : $value;
    }

    /* The root only. The recursive node schema is the API's discovery
       document's, once, rather than inlined per field. */
    protected function json(): array
    {
        return [
            'type' => 'object',
            'properties' => ['type' => ['const' => 'doc'], 'content' => ['type' => 'array']],
            'required' => ['type', 'content'],
        ];
    }

    /* Null even where the field is required: a stored value that is no
       document reads as null to the API, NotADocument being the field left
       out (cast()). */
    public function payloadSchema(Closure $ref): array
    {
        $schema = $this->schema();
        $schema['type'] = ['object', 'null'];
        $schema['properties']['content']['items'] = $ref(Document::class);

        return $schema;
    }
}
