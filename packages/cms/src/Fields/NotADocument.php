<?php

namespace Mainstay\Fields;

use InvalidArgumentException;

/* A rich text field whose property cannot hold null holds no document. */
class NotADocument extends InvalidArgumentException {}
