<?php

declare(strict_types=1);

namespace Moof\Foundation;

/** A predicate that couldn't answer, where NSPredicate would raise an exception. */
final class PredicateEvaluationException extends PredicateException
{
}
