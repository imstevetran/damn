// Mobile menu toggle
document.addEventListener('DOMContentLoaded', () => {
  const toggle = document.querySelector('.menu-toggle');
  const nav = document.querySelector('.navbar nav');
  if (toggle && nav) {
    toggle.addEventListener('click', () => {
      nav.classList.toggle('open');
    });
  }

  // Highlight current page in nav
  const currentPath = window.location.pathname.replace(/\/+$/, '') || '/index.html';
  document.querySelectorAll('.navbar nav a').forEach(link => {
    const href = link.getAttribute('href');
    if (href === currentPath || currentPath.endsWith(href)) {
      link.classList.add('active');
    }
  });

  // Animate elements on scroll
  const observer = new IntersectionObserver(
    (entries) => {
      entries.forEach(entry => {
        if (entry.isIntersecting) {
          entry.target.classList.add('animate');
          observer.unobserve(entry.target);
        }
      });
    },
    { threshold: 0.1 }
  );

  document.querySelectorAll('.animate-on-scroll').forEach(el => observer.observe(el));

  // Every code block can be copied.
  document.querySelectorAll('pre > code').forEach(codeCopy);
});

// A block's Copy button (once: a page that puts code in later calls it too).
function codeCopy(block) {
  const tools = codeTools(block.parentElement);
  if (!tools.querySelector('.code-copy')) tools.prepend(copyButton(() => block.textContent, 'code-tool code-copy'));
}

// A button that copies what `text()` gives (an editor's code changes as
// it's edited).
function copyButton(text, className) {
  const btn = document.createElement('button');
  btn.type = 'button';
  btn.className = className;
  btn.textContent = 'Copy';
  btn.title = 'Copy this code';
  let back;
  btn.addEventListener('click', async () => {
    let said = 'Copied';
    try {
      await navigator.clipboard.writeText(text().replace(/\n$/, ''));
    } catch {
      said = 'Failed';
    }
    btn.textContent = said;
    clearTimeout(back);
    back = setTimeout(() => { btn.textContent = 'Copy'; }, 1500);
  });
  return btn;
}

// The corner of a code block that holds its buttons. It stays there while a
// long line scrolls under it.
function codeTools(pre) {
  let tools = pre.querySelector(':scope > .code-tools');
  if (!tools) {
    tools = document.createElement('div');
    tools.className = 'code-tools';
    pre.appendChild(tools);
    pre.addEventListener('scroll', () => { tools.style.transform = `translateX(${pre.scrollLeft}px)`; });
  }
  return tools;
}
