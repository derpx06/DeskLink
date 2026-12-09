project('desklink', 'rust',
          version: '0.3.0',
    meson_version: '>= 1.0.0',
  default_options: [ 'buildtype=release', 'warning_level=2', 'werror=false', ],
)

i18n = import('i18n')
gnome = import('gnome')

subdir('data')
subdir('src')
subdir('po')

gnome.post_install(
     glib_compile_schemas: true,
    gtk_update_icon_cache: true,
  update_desktop_database: true,
)

# The GNOME Shell extension (gnome-shell-extension/README.md), for GNOME
# users of distribution packages; the app offers to enable it.
install_subdir('gnome-shell-extension/desklink@derx06.github.io',
  install_dir: get_option('datadir') / 'gnome-shell' / 'extensions',
)

# The Plasma 6 panel widget (plasma-widget/, docs in PLASMOID.md of the compat audit): read-only, runs
# `desklink --status-json`. Opt in with -Dplasma_widget=true; it needs nothing at build time.
if get_option('plasma_widget')
  install_subdir('plasma-widget/derx06.desklink.com.plasmoid',
    install_dir: get_option('datadir') / 'plasma' / 'plasmoids',
  )
endif

# The licences of the libraries linked in (scripts/third-party-licenses.sh),
# beside DeskLink's own COPYING.
install_data('COPYING', 'THIRD_PARTY_LICENSES',
  install_dir: get_option('datadir') / 'licenses' / 'desklink',
)

# Receive-buffer limit for the phone's screen at high quality. System-prefix
# (distribution package) installs only: not a Flatpak (/app) or a user prefix.
# Nothing is applied at install time; it takes effect at the next boot or
# `sysctl --system`, and a later sysctl.d file overrides it.
if get_option('prefix') == '/usr'
  install_data('data/60-desklink.conf',
    install_dir: '/usr/lib/sysctl.d',
  )
endif
