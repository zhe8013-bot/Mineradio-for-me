(() => {
  if (window.top !== window || window.__mrLoginLauncher) return;
  window.__mrLoginLauncher = true;
  let attempts = 0;
  function openLogin() {
    if (document.querySelector('dialog[open], [role="dialog"], input[type="password"], iframe[src*="ptlogin"]')) return;
    const links = document.querySelectorAll('header a, header button, nav a, .mod_top_login a, .top_login__link, .login_btn, .loginBtn, #loginBtn, .m-top .link, [class*="login"] > a');
    for (const link of links) {
      if (!/^(立即)?登[录陆]$/.test(link.textContent.replace(/\s/g, '')) ||
          link.closest('form') || !link.getClientRects().length) continue;
      link.click();
      return;
    }
    if (++attempts < 8) setTimeout(openLogin, 500);
  }
  setTimeout(openLogin, 650);
})();
