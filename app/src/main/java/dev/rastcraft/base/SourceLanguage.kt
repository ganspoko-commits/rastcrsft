package dev.rastcraft.base

import android.os.Bundle
import io.github.rosemoe.sora.lang.EmptyLanguage
import io.github.rosemoe.sora.lang.analysis.SimpleAnalyzeManager
import io.github.rosemoe.sora.lang.completion.CompletionPublisher
import io.github.rosemoe.sora.lang.completion.SimpleCompletionItem
import io.github.rosemoe.sora.lang.styling.MappedSpans
import io.github.rosemoe.sora.lang.styling.Styles
import io.github.rosemoe.sora.lang.styling.TextStyle
import io.github.rosemoe.sora.text.CharPosition
import io.github.rosemoe.sora.text.ContentReference
import io.github.rosemoe.sora.widget.schemes.EditorColorScheme as Color

internal class SourceLanguage(private val ext: String) : EmptyLanguage() {
    private external fun tokens(extension: String, text: String): IntArray?
    private val colors = intArrayOf(Color.TEXT_NORMAL, Color.COMMENT, Color.LITERAL,
        Color.HTML_TAG, Color.ATTRIBUTE_NAME, Color.FUNCTION_NAME, Color.KEYWORD, Color.OPERATOR)

    private val analysis = object : SimpleAnalyzeManager<Set<String>>() {
        override fun analyze(text: StringBuilder, delegate: Delegate<Set<String>>): Styles {
            val builder = MappedSpans.Builder()
            val source = text.toString()
            val data = tokens(ext, source) ?: IntArray(0)
            for (i in data.indices step 3) {
                if (delegate.isCancelled) break
                val type = data[i + 2]
                builder.addIfNeeded(data[i], data[i + 1], TextStyle.makeStyle(colors[type]))
            }
            builder.determine(source.count { it == '\n' })
            if (!delegate.isCancelled) delegate.setData(Suggestions.identifiers(source))
            return Styles(builder.build())
        }
    }

    override fun getAnalyzeManager(): SimpleAnalyzeManager<Set<String>> = analysis

    override fun requireAutoComplete(content: ContentReference, position: CharPosition,
                                     publisher: CompletionPublisher, extraArguments: Bundle) {
        val line = content.getLine(position.line).take(position.column)
        val prefix = line.takeLastWhile { it.isLetterOrDigit() || it == '_' }
        for ((word, detail) in Suggestions.matches(ext, line, prefix, analysis.data.orEmpty())) {
            publisher.addItem(SimpleCompletionItem(word, detail, prefix.length, word))
        }
    }
}
