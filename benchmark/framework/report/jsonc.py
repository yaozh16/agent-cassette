"""Render report dataclasses with field descriptions as JSONC line comments."""
from dataclasses import fields, is_dataclass
import json


def dumps(value) -> str:
    """Document each type once per file, including inherited and nested fields."""
    documented = set()

    def render(item, indent):
        child = indent + "  "
        entries = []
        if is_dataclass(item):
            # asdict() would discard metadata before we reach the nested records.
            annotate = type(item) not in documented
            documented.add(type(item))
            for field in fields(item):
                description = field.metadata.get("description", "") if annotate else ""
                comment = "".join(f"{child}// {line}\n" for line in description.splitlines())
                content = render(getattr(item, field.name), child)
                entries.append(f"{comment}{child}{json.dumps(field.name)}: {content}")
        elif isinstance(item, dict):
            for key, value in item.items():
                name = json.dumps(key, ensure_ascii=False)
                entries.append(f"{child}{name}: {render(value, child)}")
        elif isinstance(item, (list, tuple)):
            entries = [child + render(value, child) for value in item]
            return "[\n" + ",\n".join(entries) + "\n" + indent + "]" if entries else "[]"
        else:
            return json.dumps(item, ensure_ascii=False)
        return "{\n" + ",\n".join(entries) + "\n" + indent + "}" if entries else "{}"

    return render(value, "") + "\n"
