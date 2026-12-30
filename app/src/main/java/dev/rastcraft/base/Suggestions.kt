package dev.rastcraft.base

internal object Suggestions {
    private val js = "async await function return const let var for while if else switch try catch class new print console document"
    private val html = "html body head main title meta script style canvas button section div span header footer input link"
    private val words = mapOf(
        "py" to "import from def class return if elif else for while in range print input with try except lambda async await True False None base",
        "js" to js, "mjs" to js, "jsx" to js,
        "rs" to "pub use fn struct impl enum match mut let async await move trait return self String Vec Option Result",
        "html" to html, "htm" to html,
        "css" to "color background display position margin padding border width height transform animation",
        "json" to "true false null",
        "rhai" to "fn let const if else for while return print create_body circle rectangle position step gravity dynamic_body fixed_body module_call asset_load asset_read asset_release asset_clear"
    )
    private val identifier = Regex("""[\p{L}_][\p{L}\p{N}_]*""")
    fun identifiers(text: String) = identifier.findAll(text).map { it.value }.toSet()
    fun supported(ext: String) = ext in words

    fun matches(ext: String, line: String, prefix: String, local: Set<String>): Map<String,String> {
        val receiver = line.dropLast(prefix.length)
        val api = when {
            receiver.endsWith("base.") && ext == "py" -> "args circle gravity physics position read_text step"
            receiver.endsWith("base.") && ext == "js" -> "args circle gravity physics position readText step"
            else -> null
        }
        if (api == null && prefix.isBlank()) return emptyMap()
        val result = linkedMapOf<String,String>()
        fun add(word: String, kind: String) {
            if (word != prefix && word.startsWith(prefix)) result.putIfAbsent(word, kind)
        }
        if (api != null) api.split(' ').forEach { add(it, "BASE") }
        else {
            words[ext]?.split(' ')?.forEach { add(it, ext) }
            local.forEach { add(it, "файл") }
        }
        return result
    }
}
