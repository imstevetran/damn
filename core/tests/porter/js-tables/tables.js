(function (root, factory) {
	if (typeof module === 'object' && module.exports) {
		module.exports = factory();
	} else {
		root.Tables = factory();
	}
}(this, function () {
	// Splits text into rows of fields (a tiny CSV reader).
	function split(text, config) {
		var delimiter = (config && config.delimiter) || ',';
		var rows = text === '' ? [] : text.split('\n').map(function (line) { return line.split(delimiter); });
		var meta = { delimiter: delimiter, rows: rows.length, header: null };
		if (config && config.header && rows.length > 0) {
			meta.header = rows[0];
			rows = rows.slice(1);
		}
		return { data: rows, meta: meta };
	}

	// Joins rows of fields into text.
	function join(rows, delimiter) {
		return rows.map(function (r) { return r.join(delimiter || ','); }).join('\n');
	}

	return { split: split, join: join };
}));
